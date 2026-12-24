//! The pictures that come with Hale (repository `brand`), as far as they can be used.

use std::path::Path;

use hale_ui::{Portrait, t};
use serde::Deserialize;

use crate::world::Avatar;

pub const PLACE: &str = "/usr/share/hale/avatars";
/// The list is short; nobody reads an endless one.
const LIST: u64 = 64 << 10;

#[derive(Deserialize)]
struct Entry {
    name: String,
    tr: String,
    en: String,
}

/// Reads `index.json` and the pictures it names. What does not fit is left out.
pub fn read(place: &Path) -> Vec<Avatar> {
    let index = place.join("index.json");
    if std::fs::metadata(&index).map_or(true, |about| about.len() > LIST) {
        return Vec::new();
    }
    let text = std::fs::read_to_string(&index).unwrap_or_default();
    let list: Vec<Entry> = serde_json::from_str(&text).unwrap_or_else(|why| {
        eprintln!("{}: {why}", index.display());
        Vec::new()
    });
    let usable =
        list.into_iter().filter(|e| !e.name.is_empty() && hale_install::check::is_picture(&e.name));
    usable
        .filter_map(|Entry { name, tr, en }| {
            let portrait = Portrait::read(&place.join(&name).with_extension("png"))?;
            Some(Avatar { name, words: t(tr, en), portrait })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_there_and_has_a_plain_name() {
        let place = std::env::temp_dir().join(format!("hale-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        assert!(read(&place).is_empty(), "no list");
        std::fs::write(place.join("index.json"), "[{").unwrap();
        assert!(read(&place).is_empty(), "half a list");
        let entry = |name: &str| format!(r#"{{"name":"{name}","tr":"Lale","en":"Tulip"}}"#);
        let all = ["lale", "yok", "bozuk", "../lale"].map(entry).join(",");
        std::fs::write(place.join("index.json"), format!("[{all}]")).unwrap();
        std::fs::write(place.join("lale.png"), include_bytes!("../../tests/lale.png")).unwrap();
        std::fs::write(place.join("bozuk.png"), "no picture").unwrap();
        let found: Vec<_> = read(&place).into_iter().map(|a| (a.name, a.words.en)).collect();
        std::fs::remove_dir_all(&place).unwrap();
        assert_eq!(found, [("lale".to_owned(), "Tulip".into())]);
    }
}
