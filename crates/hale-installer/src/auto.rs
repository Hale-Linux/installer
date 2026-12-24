//! An installation nobody watches: `--auto PLAN`, or on the medium the kernel argument
//! `hale.auto=PLAN`, where PLAN is a file or an address. For tests, and for many computers at once.
//!
//! `hale.auto.end=restart` or `poweroff` says what comes afterwards; without it the last page
//! stays. A plan without `image` gets the one this medium installs, and one without the `mark` of
//! its disk that of the disk which has this path now.

use hale_ui::{Lang, Secret};
use serde_json::Value;

use crate::machine::Machine;
use crate::world::Image;

/// What happens after the last page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    #[default]
    Stay,
    Restart,
    PowerOff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Auto {
    /// A path or an address.
    pub plan: String,
    pub end: End,
}

impl Auto {
    #[must_use]
    pub fn new(plan: &str, end: &str) -> Option<Self> {
        let end = match end {
            "" | "stay" => End::Stay,
            "restart" => End::Restart,
            "poweroff" => End::PowerOff,
            _ => return None,
        };
        let known =
            plan.starts_with('/') || plan.starts_with("http://") || plan.starts_with("https://");
        known.then(|| Self { plan: plan.to_owned(), end })
    }

    /// Reads the kernel arguments. The last one counts, as it does for the kernel.
    #[must_use]
    pub fn from_kernel(arguments: &str) -> Option<Self> {
        let find = |name: &str| {
            arguments
                .split_whitespace()
                .rev()
                .find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
        };
        Self::new(find("hale.auto")?, find("hale.auto.end").unwrap_or_default())
    }
}

/// Fills in the image and the mark of the disk, and says which language the pages speak. The
/// engine judges the rest.
pub fn complete(plan: &Secret, image: &Image, machine: &Machine) -> Result<(Secret, Lang), String> {
    // The message of serde_json may quote what it read, and that may be a password.
    let mut value: Value = serde_json::from_str(plan.reveal())
        .map_err(|e| format!("line {}, column {}", e.line(), e.column()))?;
    let Some(fields) = value.as_object_mut() else { return Err("it is not an object".into()) };
    if !fields.get("image").is_some_and(Value::is_object) {
        fields.insert("image".into(), serde_json::to_value(image).map_err(|e| e.to_string())?);
    }
    if let Some(disk) = fields.get_mut("disk").and_then(Value::as_object_mut)
        && !disk.contains_key("mark")
        && let Some(there) =
            machine.disks.iter().find(|d| disk.get("path") == Some(&d.path.as_str().into()))
    {
        disk.insert("mark".into(), there.mark.as_str().into());
    }
    let lang = if fields.get("language").and_then(Value::as_str) == Some("en") {
        Lang::En
    } else {
        Lang::Tr
    };
    Ok((Secret::new(value.to_string()), lang))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Disk;

    #[test]
    fn the_kernel_arguments_are_read() {
        let auto =
            Auto::from_kernel("quiet hale.auto=http://10.0.2.2/plan.json hale.auto.end=poweroff\n")
                .unwrap();
        assert_eq!((auto.plan.as_str(), auto.end), ("http://10.0.2.2/plan.json", End::PowerOff));
        assert_eq!(Auto::from_kernel("hale.auto=/a hale.auto=/b").unwrap().plan, "/b");
        for nothing in
            ["quiet", "hale.auto=", "hale.auto=plan.json", "hale.auto=/a hale.auto.end=explode"]
        {
            assert_eq!(Auto::from_kernel(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn a_plan_gets_the_image_of_the_medium() {
        let image = Image::default();
        let machine = Machine::default();
        let (plan, lang) =
            complete(&Secret::new(r#"{"language":"en"}"#.into()), &image, &machine).unwrap();
        assert_eq!(lang, Lang::En);
        let value: Value = serde_json::from_str(plan.reveal()).unwrap();
        assert_eq!(value["image"]["source"], image.source);
        let own = r#"{"image":{"source":"docker://10.0.2.2:5000/x:1"}}"#;
        let (plan, _) = complete(&Secret::new(own.into()), &image, &machine).unwrap();
        assert!(plan.reveal().contains("10.0.2.2"));
    }

    #[test]
    fn a_plan_gets_the_mark_of_its_disk() {
        let disk = Disk { path: "/dev/vda".into(), mark: "5f0c".into(), ..Disk::default() };
        let machine = Machine { disks: vec![disk], ..Machine::default() };
        for (own, mark) in [
            (r#"{"disk":{"path":"/dev/vda"}}"#, Value::from("5f0c")),
            // Whoever knows better is not corrected, and an unknown disk stays unknown.
            (r#"{"disk":{"path":"/dev/vda","mark":"0"}}"#, "0".into()),
            (r#"{"disk":{"path":"/dev/vdb"}}"#, Value::Null),
            (r#"{"disk":{}}"#, Value::Null),
        ] {
            let plan = Secret::new(own.into());
            let (plan, _) = complete(&plan, &Image::default(), &machine).unwrap();
            let plan: Value = serde_json::from_str(plan.reveal()).unwrap();
            assert_eq!(plan["disk"]["mark"], mark, "{own}");
        }
    }

    #[test]
    fn a_broken_plan_is_not_quoted() {
        let plan = Secret::new(r#"{"user":{"password":gizli}}"#.into());
        let error = complete(&plan, &Image::default(), &Machine::default()).unwrap_err();
        assert!(!error.contains("gizli"), "{error}");
    }
}
