//! Text for people, always in both languages.

use serde::{Deserialize, Serialize};

/// One sentence or more, written separately in Turkish and in English.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub tr: String,
    pub en: String,
}

impl Text {
    pub fn new(tr: impl Into<String>, en: impl Into<String>) -> Self {
        Self { tr: tr.into(), en: en.into() }
    }

    /// This text followed by another one.
    #[must_use]
    pub fn then(mut self, next: &Self) -> Self {
        for (own, more) in [(&mut self.tr, &next.tr), (&mut self.en, &next.en)] {
            if !own.is_empty() && !more.is_empty() {
                own.push(' ');
            }
            own.push_str(more);
        }
        self
    }
}

/// Words that somebody else wrote, such as the label of a disk, ready for a line on a screen: no
/// invisible characters, some of which turn the text around them, and not endless.
#[must_use]
pub fn plain(text: &str, most: usize) -> String {
    let invisible = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
    };
    let words = text.split_whitespace().map(|word| word.replace(invisible, ""));
    let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(most).collect::<String>().trim_end().to_owned()
}

/// A size as it is printed on the box of a disk: `512 GB`, `1.5 TB`.
#[must_use]
pub fn size(bytes: u64, decimal_comma: bool) -> String {
    const UNITS: [(u64, &str); 4] =
        [(1_000_000_000_000, "TB"), (1_000_000_000, "GB"), (1_000_000, "MB"), (1_000, "KB")];
    let Some((unit, name)) = UNITS.into_iter().find(|(unit, _)| bytes >= *unit) else {
        return format!("{bytes} B");
    };
    let tenths = (u128::from(bytes) * 10 + u128::from(unit) / 2) / u128::from(unit);
    let (whole, tenth) = (tenths / 10, tenths % 10);
    if whole >= 10 || tenth == 0 {
        return format!("{} {name}", (tenths + 5) / 10);
    }
    let point = if decimal_comma { ',' } else { '.' };
    format!("{whole}{point}{tenth} {name}")
}

/// A sentence with a size in it, written the way each language writes numbers.
#[must_use]
pub fn sized(bytes: u64, tr: impl Fn(&str) -> String, en: impl Fn(&str) -> String) -> Text {
    Text::new(tr(&size(bytes, true)), en(&size(bytes, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_with_one_space() {
        let both = Text::new("Bir.", "One.").then(&Text::new("İki.", "Two."));
        assert_eq!(both, Text::new("Bir. İki.", "One. Two."));
        let one = Text::default().then(&Text::new("İki.", "Two."));
        assert_eq!(one, Text::new("İki.", "Two."));
    }

    #[test]
    fn words_of_somebody_else_stay_on_their_line() {
        let label = "Bo\u{202e}elah\u{202c}\u{200b}\u{1b}[31m <b>\n second\tline\u{2028}end ";
        assert_eq!(plain(label, 64), "Boelah[31m <b> second line end");
        assert_eq!(plain("Aile fotoğrafları", 64), "Aile fotoğrafları");
        assert_eq!(plain("写真 🙂", 64), "写真 🙂");
        assert_eq!(plain(&"ş".repeat(400), 64), "ş".repeat(64));
        assert_eq!(plain("one two", 4), "one");
        assert_eq!(plain("\u{202e}", 64), "");
    }

    #[test]
    fn sizes_read_like_on_the_box() {
        assert_eq!(size(512_110_190_592, false), "512 GB");
        assert_eq!(size(1_500_301_910_016, false), "1.5 TB");
        assert_eq!(size(1_500_301_910_016, true), "1,5 TB");
        assert_eq!(size(2_000_398_934_016, true), "2 TB");
        assert_eq!(size(16_008_609_792, true), "16 GB");
        assert_eq!(size(999, true), "999 B");
        assert_eq!(size(0, true), "0 B");
        assert_eq!(size(1_000, true), "1 KB");
    }
}
