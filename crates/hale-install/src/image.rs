//! The system image in the registry: its address, its size, and what went wrong with it.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::engine::{Done, Engine, Stop};
use crate::messages as say;
use crate::plan::Image;
use crate::runner::{Answer, Cmd, Flow, RunError};
use crate::storage::WORK;
use crate::text::Text;

/// Where bootc looks for the key to a registry that is not public, first one first.
const KEYS: [&str; 3] =
    ["/run/ostree/auth.json", "/etc/ostree/auth.json", "/usr/lib/ostree/auth.json"];

/// The address of an image: `docker://ghcr.io/hale-linux/hale:45`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub host: String,
    pub path: String,
    pub tag: Option<String>,
    pub digest: Option<String>,
}

impl Reference {
    #[must_use]
    pub fn parse(address: &str) -> Option<Self> {
        let rest = address.strip_prefix("docker://")?;
        let (rest, digest) = match rest.split_once('@') {
            Some((rest, digest)) => (rest, Some(digest)),
            None => (rest, None),
        };
        let (host, path) = rest.split_once('/')?;
        let (path, tag) = match path.rsplit_once(':') {
            Some((path, tag)) => (path, Some(tag)),
            None => (path, None),
        };
        let word = |s: &str, more: &[u8]| {
            !s.is_empty()
                && s.len() <= 200
                && s.starts_with(|c: char| c.is_ascii_alphanumeric())
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
        };
        let (name, port) = host.split_once(':').unwrap_or((host, "1"));
        let host_ok = word(name, b".-")
            && port.parse::<u16>().is_ok_and(|p| p > 0)
            && (host.contains(['.', ':']) || host == "localhost");
        let path_ok = path
            .split('/')
            .all(|part| word(part, b"._-") && !part.bytes().any(|b| b.is_ascii_uppercase()));
        let digest_ok = digest.is_none_or(|d| {
            d.strip_prefix("sha256:")
                .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        });
        let all_ok = host_ok && path_ok && tag.is_none_or(|t| word(t, b"._-")) && digest_ok;
        all_ok.then(|| Self {
            host: host.into(),
            path: path.into(),
            tag: tag.map(Into::into),
            digest: digest.map(Into::into),
        })
    }

    /// Exactly this version of the image, whatever happens to its tag meanwhile.
    #[must_use]
    pub fn pinned(&self, digest: &str) -> String {
        format!("docker://{}/{}@{digest}", self.host, self.path)
    }

    /// The page that answers when the registry can be reached.
    #[must_use]
    pub fn door(&self, insecure: bool) -> String {
        let scheme = if insecure { "http" } else { "https" };
        format!("{scheme}://{}/v2/", self.host)
    }

    /// The registry runs on this computer: the medium brings the system along.
    #[must_use]
    pub fn is_here(&self) -> bool {
        self.number().is_some_and(|ip| ip.is_loopback())
    }

    /// The registry is on this computer or in the same house.
    #[must_use]
    pub fn is_near(&self) -> bool {
        self.number().is_some_and(|ip| ip.is_loopback() || ip.is_private() || ip.is_link_local())
    }

    /// The address of the registry when it is given as a number. What a name leads to is not known.
    fn number(&self) -> Option<Ipv4Addr> {
        match self.host.split(':').next()? {
            "localhost" => Some(Ipv4Addr::LOCALHOST),
            name => name.parse().ok(),
        }
    }
}

/// What will be installed, looked up before anything is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The address with the exact version.
    pub source: String,
    /// Bytes to download.
    pub size: u64,
    pub door: String,
    /// It is on the medium, nothing has to come over a network.
    pub here: bool,
    /// The registry has no encrypted connection.
    pub insecure: bool,
}

/// How long the questions about an image may take when there is a spare.
const LIMIT: Duration = Duration::from_secs(30);

/// Asks for the image of the plan, and when it cannot be had for the spare on the medium.
pub fn choose(e: &mut Engine<'_>, image: &Image) -> Done<Found> {
    let Some(spare) = image.spare() else { return find(e, image, None) };
    match find(e, image, Some(Instant::now() + LIMIT)) {
        Err(Stop::Failed(_)) => {
            e.log.line("the newer system cannot be had; the one on the medium is installed");
            find(e, &spare, None)
        }
        found => found,
    }
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    layers: Vec<Layer>,
    /// Filled when the address leads to a list with one image for each kind of processor.
    #[serde(default)]
    manifests: Vec<Listed>,
}

#[derive(Deserialize)]
struct Layer {
    digest: String,
    size: u64,
}

#[derive(Deserialize)]
struct Listed {
    digest: String,
    platform: Option<Platform>,
}

#[derive(Deserialize)]
struct Platform {
    architecture: String,
    os: String,
}

/// Asks the registry for the image. After this the disk may be written. `until` is for an image
/// that is only nice to have: then nothing is waited for, and only a clear yes counts.
pub fn find(e: &mut Engine<'_>, image: &Image, until: Option<Instant>) -> Done<Found> {
    let Some(address) = Reference::parse(&image.source) else {
        return Err(e.fail(say::image_address(), "the source is not an address"));
    };
    let door = address.door(image.insecure);
    if image.insecure {
        allow_insecure(e, &address)?;
    }
    let text = inspect(e, image, &image.source, until)?;
    let digest = match &address.digest {
        Some(digest) => digest.clone(),
        None => digest_of(&text),
    };
    let mut manifest = parse(e, &text)?;
    if manifest.layers.is_empty() {
        let architecture = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        };
        let ours = manifest.manifests.iter().find(|m| {
            m.platform.as_ref().is_some_and(|p| p.architecture == architecture && p.os == "linux")
        });
        let Some(ours) = ours else {
            return Err(e.fail(say::image_missing(), "no image for this processor"));
        };
        let text = inspect(e, image, &address.pinned(&ours.digest), until)?;
        manifest = parse(e, &text)?;
    }
    let mut seen = BTreeSet::new();
    let size = manifest
        .layers
        .iter()
        .filter(|layer| seen.insert(&layer.digest))
        .map(|layer| layer.size)
        .sum();
    if size == 0 {
        return Err(e.fail(say::image_missing(), "the image has no layers"));
    }
    let source = address.pinned(&digest);
    e.log.line(&format!("image: {source}, {size} bytes in {} layers", seen.len()));
    ask_for_signature(e, image, &source, until)?;
    Ok(Found { source, size, door, here: address.is_here(), insecure: image.insecure })
}

fn parse(e: &mut Engine<'_>, text: &str) -> Done<Manifest> {
    serde_json::from_str(text)
        .map_err(|why| e.fail(say::image_missing(), &format!("strange manifest: {why}")))
}

/// Gets the manifest exactly as the registry has it.
pub fn inspect(
    e: &mut Engine<'_>,
    image: &Image,
    address: &str,
    until: Option<Instant>,
) -> Done<String> {
    let mut cmd = Cmd::look("skopeo").args(["inspect", "--raw"]);
    if until.is_none() {
        cmd = cmd.args(["--retry-times", "2"]);
    }
    ask(e, image, cmd, address, until)
}

/// Asks the registry something, with the key and the kind of connection that belong to it.
pub fn ask(
    e: &mut Engine<'_>,
    image: &Image,
    mut cmd: Cmd,
    address: &str,
    until: Option<Instant>,
) -> Done<String> {
    if image.insecure {
        cmd = cmd.arg("--tls-verify=false");
    }
    if let Some(key) = key(e) {
        cmd = cmd.args(["--authfile", key]);
    }
    match call(e, &cmd.arg(address).long(), until) {
        Ok(answer) => Ok(answer.text),
        Err(RunError::Cancelled) => Err(Stop::Cancelled),
        Err(why) => {
            let why = why.to_string();
            let trouble = Trouble::of(&why);
            Err(e.fail(trouble.text(), &why))
        }
    }
}

/// Runs a program that asks the network, no longer than until then.
fn call(e: &mut Engine<'_>, cmd: &Cmd, until: Option<Instant>) -> Result<Answer, RunError> {
    e.runner.run(cmd, &mut |_| {
        if until.is_some_and(|until| Instant::now() >= until) { Flow::Stop } else { Flow::On }
    })
}

/// The medium may have a rule that wants a signature. bootc obeys it, but only when the disk is
/// already erased, so the same door is tried here first. Only a clear answer ends the installation;
/// whatever else goes wrong with this question is no reason to give up.
fn ask_for_signature(
    e: &mut Engine<'_>,
    image: &Image,
    source: &str,
    until: Option<Instant>,
) -> Done {
    let mut cmd = Cmd::look("ostree").args(["container", "info"]).long();
    if image.insecure {
        cmd = cmd.env("CONTAINERS_REGISTRIES_CONF", registries());
    }
    if let Some(key) = key(e) {
        cmd = cmd.env("REGISTRY_AUTH_FILE", key);
    }
    let why = match call(e, &cmd.arg(format!("ostree-unverified-image:{source}")), until) {
        Ok(_) => return Ok(()),
        Err(RunError::Cancelled) => return Err(Stop::Cancelled),
        Err(why) => why.to_string(),
    };
    match Trouble::of(&why) {
        clear @ (Trouble::Unsigned | Trouble::Connection) => Err(e.fail(clear.text(), &why)),
        other if until.is_some() => Err(e.fail(other.text(), &why)),
        _ => {
            e.log.line(&format!("the rule for signatures could not be asked: {why}"));
            Ok(())
        }
    }
}

fn key(e: &Engine<'_>) -> Option<&'static str> {
    KEYS.into_iter().find(|key| e.live.is_file(key))
}

/// Settings for programs that have no option for a registry without encryption.
#[must_use]
pub fn registries() -> String {
    format!("{WORK}/registries.conf")
}

fn allow_insecure(e: &mut Engine<'_>, address: &Reference) -> Done {
    let registry = format!(
        "unqualified-search-registries = []\n\n[[registry]]\nlocation = \"{}\"\ninsecure = true\n",
        address.host
    );
    let result = e
        .files
        .make_dir(WORK, 0o755)
        .and_then(|()| e.files.write(&registries(), registry.as_bytes(), 0o644));
    e.io("registries.conf", result, say::system_failed())
}

#[must_use]
pub fn digest_of(manifest: &str) -> String {
    let mut text = String::from("sha256:");
    for byte in Sha256::digest(manifest.as_bytes()) {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Why a download failed, as far as the programs that did it say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Connection,
    Clock,
    Missing,
    Refused,
    Unsigned,
    Full,
    Other,
}

impl Trouble {
    #[must_use]
    pub fn of(output: &str) -> Self {
        let output = output.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| output.contains(w));
        // The order matters: a full disk also breaks connections.
        if has(&["no space left", "insufficient free space", "disk quota exceeded"]) {
            Self::Full
        } else if has(&[
            "a signature was required",
            "signatures were accepted",
            "signature verification failed",
            "is rejected by policy",
        ]) {
            Self::Unsigned
        } else if has(&["not yet valid", "certificate has expired"]) {
            Self::Clock
        } else if has(&["manifest unknown", "name unknown", "manifest_unknown", "404 (not found)"])
        {
            Self::Missing
        } else if has(&[
            "unauthorized",
            "authentication required",
            "access to the resource is denied",
            "403 (forbidden)",
        ]) {
            Self::Refused
        } else if has(&[
            "connection refused",
            "connection reset",
            "connection timed out",
            "no such host",
            "name resolution",
            "network is unreachable",
            "no route to host",
            "i/o timeout",
            "deadline exceeded",
            "timeout",
            "unexpected eof",
            "server misbehaving",
            "bad gateway",
            "service unavailable",
            "too many requests",
            "error pinging container registry",
        ]) {
            Self::Connection
        } else {
            Self::Other
        }
    }

    #[must_use]
    pub fn text(self) -> Text {
        match self {
            Self::Connection => say::no_connection(),
            Self::Clock => say::clock_wrong(),
            Self::Missing => say::image_missing(),
            Self::Refused => say::image_refused(),
            Self::Unsigned => say::image_unsigned(),
            Self::Full => say::disk_full(),
            Self::Other => say::system_failed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_addresses() {
        let plain = Reference::parse("docker://ghcr.io/hale-linux/hale:45").unwrap();
        assert_eq!(plain.host, "ghcr.io");
        assert_eq!(plain.path, "hale-linux/hale");
        assert_eq!(plain.tag.as_deref(), Some("45"));
        assert_eq!(plain.door(false), "https://ghcr.io/v2/");
        let digest = format!("sha256:{}", "ab".repeat(32));
        assert_eq!(plain.pinned(&digest), format!("docker://ghcr.io/hale-linux/hale@{digest}"));
        let local = Reference::parse("docker://10.0.2.2:5000/hale").unwrap();
        assert_eq!(local.host, "10.0.2.2:5000");
        assert_eq!(local.tag, None);
        assert_eq!(local.door(true), "http://10.0.2.2:5000/v2/");
        let both = Reference::parse(&format!("docker://ghcr.io/a/b:1@{digest}")).unwrap();
        assert_eq!(both.digest.as_deref(), Some(digest.as_str()));
    }

    #[test]
    fn knows_the_registry_of_the_medium() {
        let here =
            |a: &str| Reference::parse(&format!("docker://{a}/hale/hale:45")).unwrap().is_here();
        assert!(here("127.0.0.1:5000") && here("localhost") && here("localhost:5000"));
        assert!(!here("ghcr.io") && !here("10.0.2.2:5000") && !here("127.example.org"));
        let near =
            |a: &str| Reference::parse(&format!("docker://{a}/hale/hale:45")).unwrap().is_near();
        assert!(near("localhost:5000") && near("10.0.2.2:5000") && near("192.168.1.10"));
        assert!(!near("ghcr.io") && !near("8.8.8.8:5000") && !near("10.example.org"));
    }

    #[test]
    fn refuses_what_is_not_an_address() {
        for address in [
            "",
            "docker://",
            "docker://hale",
            "docker://hale/hale",
            "ghcr.io/hale-linux/hale:45",
            "oci:/tmp/hale",
            "docker://ghcr.io/Hale/hale",
            "docker://ghcr.io/hale:45 --privileged",
            "docker://ghcr.io/../hale",
            "docker://ghcr.io/hale@sha256:123",
            "docker://ghcr.io:99999/hale",
            "docker://ghcr.io//hale",
            "docker://-x.y/hale",
            "docker://ghcr.io/hale:",
        ] {
            assert_eq!(Reference::parse(address), None, "{address}");
        }
    }

    #[test]
    fn digest_is_over_the_exact_bytes() {
        assert_eq!(
            digest_of("{}"),
            "sha256:44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }

    #[test]
    fn understands_why_a_download_failed() {
        // Lines as skopeo 1.25 and bootc 1.17 print them.
        for (line, trouble) in [
            (
                "FATA[0000] Error parsing image name \"docker://ghcr.io/x\": pinging container registry ghcr.io: Get \"https://ghcr.io/v2/\": dial tcp: lookup ghcr.io on 127.0.0.53:53: server misbehaving",
                Trouble::Connection,
            ),
            ("dial tcp 10.0.2.2:5000: connect: connection refused", Trouble::Connection),
            (
                "tls: failed to verify certificate: x509: certificate has expired or is not yet valid: current time 2019-01-01T00:00:00Z is before 2026-01-01",
                Trouble::Clock,
            ),
            ("reading manifest 45 in ghcr.io/hale-linux/hale: manifest unknown", Trouble::Missing),
            (
                "Requesting bearer token: received unexpected HTTP status: 403 (Forbidden)",
                Trouble::Refused,
            ),
            (
                "error: Installing to filesystem: Creating ostree deployment: Pulling: Processing tar: write: No space left on device",
                Trouble::Full,
            ),
            (
                "error: Fetching manifest: failed to invoke method OpenImage: A signature was required, but no signature exists",
                Trouble::Unsigned,
            ),
            (
                "error: Fetching manifest: failed to invoke method OpenImage: None of the signatures were accepted, reasons: cryptographic signature verification failed: invalid signature when validating ASN.1 encoded signature",
                Trouble::Unsigned,
            ),
            (
                "error: Fetching manifest: failed to invoke method OpenImage: Running image docker://ghcr.io/hale-linux/hale:45 is rejected by policy.",
                Trouble::Unsigned,
            ),
            ("error: something else", Trouble::Other),
        ] {
            assert_eq!(Trouble::of(line), trouble, "{line}");
        }
    }
}
