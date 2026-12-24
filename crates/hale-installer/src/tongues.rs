//! The languages these pages speak beside Turkish and English: `data/lang`, one file for each, with the
//! English texts and their translations.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use hale_ui::Tongue;

type All = [(&'static str, Arc<Tongue>); 4];

static ALL: LazyLock<All> = LazyLock::new(|| {
    [
        ("de", include_str!("../data/lang/de.json")),
        ("fr", include_str!("../data/lang/fr.json")),
        ("es", include_str!("../data/lang/es.json")),
        ("az", include_str!("../data/lang/az.json")),
    ]
    .map(|(code, text)| {
        let pairs: BTreeMap<String, String> = serde_json::from_str(text).unwrap_or_default();
        (code, Arc::new(Tongue::new(code, pairs)))
    })
});

/// The language with this code; `None` for Turkish and English, which are in the pages themselves.
#[must_use]
pub fn of(code: Option<&str>) -> Option<Arc<Tongue>> {
    ALL.iter().find(|(c, _)| Some(*c) == code).map(|(_, tongue)| Arc::clone(tongue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_says_the_same_things() {
        let read = |text: &str| -> BTreeMap<String, String> { serde_json::from_str(text).unwrap() };
        let all = [
            read(include_str!("../data/lang/de.json")),
            read(include_str!("../data/lang/fr.json")),
            read(include_str!("../data/lang/es.json")),
            read(include_str!("../data/lang/az.json")),
        ];
        for other in &all[1..] {
            let (one, two): (Vec<_>, Vec<_>) = (all[0].keys().collect(), other.keys().collect());
            assert_eq!(one, two);
        }
        for (en, to) in all.iter().flatten() {
            assert!(!to.trim().is_empty(), "{en}");
            // A gap that is lost would swallow a name or a size.
            let gaps = to.matches('{').count();
            assert_eq!(en.matches("{}").count(), gaps, "{en}: {to}");
            assert!(!to.contains('—') && !to.contains('!'), "{to}");
        }
    }
}
