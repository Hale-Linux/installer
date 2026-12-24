//! Is there a newer system on the internet than the one this medium carries? Asked before the
//! summary, so that the person reads which one is taken. Any trouble means: the one on the medium.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::engine::{Done, Engine};
use crate::image::{self, Reference};
use crate::messages as say;
use crate::plan::{Image, Spare};
use crate::runner::Cmd;

/// How long all questions together may take.
const LIMIT: Duration = Duration::from_secs(20);

/// The public key of Hale. Without it the rule for signatures accepts everything, so nothing from
/// the internet can be told from a forgery.
const KEY: &str = "/usr/share/pki/containers/hale.pub";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The registry has a newer one, and the rule for signatures accepts it.
    Newer,
    /// The registry has nothing newer.
    Same,
    /// Nobody could tell in time.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Newest {
    pub state: State,
    /// What belongs into the plan: the newer one with the medium as its spare, or what was asked.
    pub image: Image,
    /// Bytes to download, 0 for the one on the medium.
    pub bytes: u64,
}

/// `image` is the one of the medium; its `target` says where newer ones come from.
pub fn look(e: &mut Engine<'_>, image: &Image) -> Newest {
    look_until(e, image, Instant::now() + LIMIT)
}

fn look_until(e: &mut Engine<'_>, image: &Image, until: Instant) -> Newest {
    let (state, newer) = match ask(e, image, Some(until)) {
        Ok(Some(newer)) => (State::Newer, Some(newer)),
        Ok(None) => (State::Same, None),
        Err(_) => (State::Unknown, None),
    };
    let (image, bytes) = newer.unwrap_or_else(|| (image.clone(), 0));
    Newest { state, image, bytes }
}

fn ask(e: &mut Engine<'_>, here: &Image, until: Option<Instant>) -> Done<Option<(Image, u64)>> {
    if !e.live.is_file(KEY) {
        return Err(
            e.fail(say::image_missing(), "no key on the medium to check a newer system with")
        );
    }
    let source = format!("docker://{}", here.target);
    let addresses = (Reference::parse(&here.source), Reference::parse(&source));
    let (Some(own), Some(_)) = addresses else {
        return Err(e.fail(say::image_address(), "the addresses of the image are not valid"));
    };
    if !own.is_here() {
        return Err(e.fail(say::image_address(), "the medium does not carry an image"));
    }
    let there = Image {
        source,
        target: here.target.clone(),
        insecure: false,
        spare: Some(Spare { source: here.source.clone(), insecure: here.insecure }),
    };
    let found = image::find(e, &there, until)?;
    let own = own.pinned(&image::digest_of(&image::inspect(e, here, &here.source, until)?));
    if found.source.rsplit('@').next() == own.rsplit('@').next() {
        return Ok(None);
    }
    // Another image is not a newer one: the medium may be made from a system not yet published.
    let theirs = created(e, &there, &found.source, until)?;
    let ours = created(e, here, &own, until)?;
    e.log.line(&format!("the medium has a system of {ours}, the registry one of {theirs}"));
    Ok((theirs > ours).then_some((Image { source: found.source, ..there }, found.size)))
}

/// When an image was made, to the second. These are in universal time and compare as text.
fn created(
    e: &mut Engine<'_>,
    image: &Image,
    address: &str,
    until: Option<Instant>,
) -> Done<String> {
    #[derive(Deserialize)]
    struct Config {
        created: String,
    }
    let cmd = Cmd::look("skopeo").args(["inspect", "--config"]);
    let text = image::ask(e, image, cmd, address, until)?;
    let when = serde_json::from_str::<Config>(&text).ok().and_then(|c| second(&c.created));
    when.ok_or_else(|| e.fail(say::image_missing(), "the image does not say when it was made"))
}

/// `2026-12-24T03:28:25.123Z` without its fraction; nothing when it is another kind of time.
fn second(time: &str) -> Option<String> {
    let (whole, rest) = time.split_at_checked(19)?;
    let shape: String = whole.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    let fraction = rest.strip_suffix('Z')?;
    let fraction_ok = fraction.is_empty()
        || fraction.strip_prefix('.').is_some_and(|f| f.bytes().all(|b| b.is_ascii_digit()));
    (shape == "0000-00-00T00:00:00" && fraction_ok).then(|| whole.to_owned())
}

#[cfg(test)]
#[path = "newest_tests.rs"]
mod tests;
