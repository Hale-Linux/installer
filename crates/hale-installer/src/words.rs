//! Small helpers for sentences in both languages.

use hale_ui::{Lang, Words, t};

/// A size as it is printed on the box of a disk: `512 GB`, `1,5 TB`.
#[must_use]
pub fn size(bytes: u64) -> Words {
    let of = |comma| hale_install::text::size(bytes, comma).replace(' ', "\u{a0}");
    t(of(true), of(false))
}

/// `a, b ve c` and `a, b and c`.
#[must_use]
pub fn list(all: &[Words]) -> Words {
    let join = |lang: Lang, and: &str| {
        let names: Vec<&str> = all.iter().map(|w| w.get(lang)).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => (*one).to_owned(),
            [first @ .., last] => format!("{} {and} {last}", first.join(", ")),
        }
    };
    t(join(Lang::Tr, "ve"), join(Lang::En, "and"))
}

/// `8 adımın 3’üncüsü`, `step 3 of 8`.
#[must_use]
pub fn step(number: usize, of: usize) -> Words {
    const ENDS: [&str; 10] = [
        "uncusu",
        "incisi",
        "ncisi",
        "üncüsü",
        "üncüsü",
        "incisi",
        "ncısı",
        "ncisi",
        "incisi",
        "uncusu",
    ];
    let end = ENDS[number % 10];
    t(format!("{of} adımın {number}’{end}"), format!("step {number} of {of}"))
}

/// A number of things: English needs to know whether it is one.
#[must_use]
pub fn count(n: usize, tr: &str, one: &str, many: &str) -> Words {
    t(format!("{n} {tr}"), format!("{n} {}", if n == 1 { one } else { many }))
}

/// Letters without what is above and below them, small, for searching and for names of accounts.
/// Turkish, Azerbaijani and the languages of western and central Europe are covered.
#[must_use]
pub fn fold(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        let to =
            match c {
                'ı' | 'İ' | 'í' | 'Í' | 'î' | 'Î' | 'ì' | 'Ì' | 'ï' | 'Ï' | 'ī' | 'Ī' => {
                    "i"
                }
                'ş' | 'Ş' | 'ș' | 'Ș' | 'š' | 'Š' | 'ś' | 'Ś' => "s",
                'ğ' | 'Ğ' | 'ģ' | 'Ģ' => "g",
                'ü' | 'Ü' | 'ú' | 'Ú' | 'û' | 'Û' | 'ù' | 'Ù' | 'ū' | 'Ū' | 'ů' | 'Ů' | 'ű'
                | 'Ű' => "u",
                'ö' | 'Ö' | 'ó' | 'Ó' | 'ô' | 'Ô' | 'ò' | 'Ò' | 'õ' | 'Õ' | 'ø' | 'Ø' | 'ő'
                | 'Ő' => "o",
                'ç' | 'Ç' | 'ć' | 'Ć' | 'č' | 'Č' => "c",
                'ə' | 'Ə' | 'é' | 'É' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' | 'ē' | 'Ē' | 'ę'
                | 'Ę' | 'ě' | 'Ě' => "e",
                'á' | 'Á' | 'à' | 'À' | 'â' | 'Â' | 'ä' | 'Ä' | 'ã' | 'Ã' | 'å' | 'Å' | 'ā'
                | 'Ā' | 'ă' | 'Ă' | 'ą' | 'Ą' => "a",
                'ñ' | 'Ñ' | 'ń' | 'Ń' | 'ň' | 'Ň' | 'ņ' | 'Ņ' => "n",
                'ý' | 'Ý' | 'ÿ' => "y",
                'ž' | 'Ž' | 'ź' | 'Ź' | 'ż' | 'Ż' => "z",
                'ł' | 'Ł' | 'ľ' | 'Ľ' | 'ĺ' | 'ļ' | 'Ļ' => "l",
                'ř' | 'Ř' | 'ŕ' => "r",
                'ť' | 'Ť' | 'ț' | 'Ț' | 'ţ' | 'Ţ' => "t",
                'ď' | 'Ď' | 'đ' | 'Đ' | 'ð' | 'Ð' => "d",
                'ķ' | 'Ķ' => "k",
                'ß' => "ss",
                'æ' | 'Æ' => "ae",
                'œ' | 'Œ' => "oe",
                'þ' | 'Þ' => "th",
                '’' | '\'' => "",
                c => {
                    plain.extend(c.to_lowercase());
                    continue;
                }
            };
        plain.push_str(to);
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_read_like_sentences() {
        let all =
            [t("Windows", "Windows"), t("Belgeler", "Documents"), t("2 bölüm", "2 partitions")];
        assert_eq!(list(&all).tr, "Windows, Belgeler ve 2 bölüm");
        assert_eq!(list(&all).en, "Windows, Documents and 2 partitions");
        assert_eq!(list(&all[..1]).en, "Windows");
        assert!(list(&[]).is_empty());
    }

    #[test]
    fn numbers_get_their_turkish_ending() {
        let ends = [
            "1’incisi",
            "2’ncisi",
            "3’üncüsü",
            "4’üncüsü",
            "5’incisi",
            "6’ncısı",
            "7’ncisi",
            "8’incisi",
            "9’uncusu",
        ];
        for (n, end) in ends.iter().enumerate() {
            assert_eq!(step(n + 1, 9).tr, format!("9 adımın {end}"));
        }
        assert_eq!(step(10, 10).tr, "10 adımın 10’uncusu");
        assert_eq!(step(2, 8).en, "step 2 of 8");
    }

    #[test]
    fn turkish_letters_become_plain_ones() {
        assert_eq!(fold("IŞIK İnci Çağrı Güldöş"), "isik inci cagri guldos");
        assert_eq!(fold("Əli Ståle Łódź Großmann"), "eli stale lodz grossmann");
    }
}
