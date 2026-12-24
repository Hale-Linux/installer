//! Names of accounts and the strength of passwords.

use hale_ui::{Words, t};

use crate::words::fold;

/// The longest name an account can have.
pub const LONGEST: usize = 31;

/// An account name for a person: the first name, in plain letters. `Çağrı Işık` becomes `cagri`.
/// Empty when nothing of the name can be written that way.
#[must_use]
pub fn account(full_name: &str) -> String {
    let plain = fold(full_name);
    let words = plain.split_whitespace().map(|word| {
        let word: String = word.chars().filter(char::is_ascii_alphanumeric).collect();
        word.trim_start_matches(|c: char| c.is_ascii_digit()).to_owned()
    });
    // A title or a single letter is not how somebody wants to be called.
    const TITLES: [&str; 6] = ["dr", "prof", "doc", "mr", "mrs", "ms"];
    let words: Vec<String> = words.filter(|w| !w.is_empty()).collect();
    let name =
        words.iter().find(|w| w.len() > 1 && !TITLES.contains(&w.as_str())).or(words.first());
    name.map(|n| n.chars().take(LONGEST).collect()).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Weak,
    Fair,
    Strong,
}

/// The first ones everybody tries, folded.
const KNOWN: &[&str] = &[
    "password",
    "passwort",
    "motdepasse",
    "contrasena",
    "sifre",
    "parola",
    "qwerty",
    "qwertz",
    "azerty",
    "asdfgh",
    "asdasd",
    "zxcvbn",
    "123456",
    "654321",
    "123123",
    "112233",
    "111111",
    "000000",
    "abc123",
    "iloveyou",
    "seniseviyorum",
    "admin",
    "letmein",
    "welcome",
    "hosgeldin",
    "merhaba",
    "galatasaray",
    "fenerbahce",
    "besiktas",
    "trabzonspor",
    "istanbul",
    "turkiye",
    "ataturk",
    "dragon",
    "monkey",
    "football",
    "hale",
    "linux",
];

/// How hard a password is to guess. `about` are words others know about the person: names.
///
/// Every letter counts, except those that follow from the one before, and those of words that
/// everybody tries first.
#[must_use]
pub fn strength(password: &str, about: &[&str]) -> Strength {
    let plain = fold(password);
    let mut free: Vec<bool> = vec![true; plain.chars().count()];
    let about: Vec<String> =
        about.iter().flat_map(|a| a.split_whitespace().map(fold)).filter(|w| w.len() > 2).collect();
    for word in KNOWN.iter().copied().chain(about.iter().map(String::as_str)) {
        for (at, found) in plain.match_indices(word) {
            let start = plain[..at].chars().count();
            let len = found.chars().count();
            // Its first letter still counts: that it is there has to be guessed as well.
            free[start + 1..start + len].fill(false);
        }
    }
    let letters: Vec<char> = plain.chars().collect();
    for i in 1..letters.len() {
        let (a, b) = (letters[i - 1] as i64, letters[i] as i64);
        if (b - a).abs() <= 1 {
            free[i] = false;
        }
    }
    let counted = free.iter().filter(|f| **f).count() as f32;
    let has = |test: fn(&char) -> bool| password.chars().any(|c| test(&c));
    let mut kinds = 0.0;
    kinds += f32::from(u8::from(has(|c| c.is_lowercase())));
    kinds += f32::from(u8::from(has(|c| c.is_uppercase())));
    kinds += f32::from(u8::from(has(char::is_ascii_digit)));
    kinds += f32::from(u8::from(has(|c| !c.is_alphanumeric())));
    // One kind of letters gives about 4 bits, each further one a little more.
    let bits = counted * (3.4 + 0.6 * kinds);
    if bits < 30.0 {
        Strength::Weak
    } else if bits < 48.0 {
        Strength::Fair
    } else {
        Strength::Strong
    }
}

impl Strength {
    /// What to tell the person.
    #[must_use]
    pub fn words(self) -> Words {
        match self {
            Strength::Weak => t(
                "Zayıf, kolay tahmin edilir. Birkaç sözcük yan yana daha iyidir.",
                "Weak, easy to guess. A few words in a row are better.",
            ),
            Strength::Fair => t(
                "İdare eder. Biraz daha uzunu güçlü olur.",
                "Fair. A little longer would make it strong.",
            ),
            Strength::Strong => t("Güçlü.", "Strong."),
        }
    }
}

/// Plain letters, numbers and dashes, as a network wants it: what remains of `text`.
#[must_use]
pub fn computer(text: &str) -> String {
    let plain = fold(text).replace([' ', '_', '.'], "-");
    plain.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(63).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_get_plain_first_names() {
        for (full, account_name) in [
            ("Işıl Güneş", "isil"),
            ("Çağrı Öztürk", "cagri"),
            ("İbrahim", "ibrahim"),
            ("ŞEYMA NUR", "seyma"),
            ("Dr. Ayşe Kaya", "ayse"),
            ("M. Kemal", "kemal"),
            ("Jean-Luc", "jeanluc"),
            ("3 Ali", "ali"),
            ("O", "o"),
            ("", ""),
            ("Иван", ""),
        ] {
            assert_eq!(account(full), account_name, "{full}");
        }
        assert_eq!(account(&"a".repeat(60)).len(), LONGEST);
    }

    #[test]
    fn known_words_and_rows_of_keys_are_weak() {
        for weak in [
            "123456",
            "sifre123",
            "Galatasaray1905",
            "aaaaaaaaaaaa",
            "abcdefgh",
            "deniz2024",
            "Parola",
            "qwerty12",
        ] {
            assert_eq!(strength(weak, &["Deniz Kaya", "deniz"]), Strength::Weak, "{weak}");
        }
    }

    #[test]
    fn length_makes_a_password_strong() {
        assert_eq!(strength("mavi kapı tren", &[]), Strength::Strong);
        assert_eq!(strength("q7R!m2Zp", &[]), Strength::Fair);
        assert_eq!(strength("q7R!m2Zp#Wk4", &[]), Strength::Strong);
    }

    #[test]
    fn computers_have_simple_names() {
        assert_eq!(computer("Ada'nın Bilgisayarı"), "adanin-bilgisayari");
        assert_eq!(computer("ev_pc.2"), "ev-pc-2");
    }
}
