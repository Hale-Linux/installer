//! The languages, keyboards and time zones to choose from.

use hale_ui::{Lang, Words, t};

use crate::words::fold;

/// A language the new system can speak.
pub struct Language {
    /// In the language itself.
    pub name: &'static str,
    /// The language of these pages and of the parts Hale makes itself.
    pub speaks: Lang,
    pub locale: &'static str,
    /// Position in [`KEYBOARDS`] and the time zone that usually go with it.
    keyboard: (&'static str, &'static str),
    pub zone: &'static str,
    /// How one says hello.
    pub greeting: &'static str,
    /// The language of these pages where it is neither Turkish nor English: a file of `data/lang`.
    pub tongue: Option<&'static str>,
    /// Said in the language itself when Hale's own programs do not speak it yet.
    pub note: &'static str,
}

pub const LANGUAGES: [Language; 6] = [
    Language {
        name: "Türkçe",
        speaks: Lang::Tr,
        locale: "tr_TR.UTF-8",
        keyboard: ("tr", ""),
        zone: "Europe/Istanbul",
        greeting: "Merhaba",
        tongue: None,
        note: "",
    },
    Language {
        name: "English",
        speaks: Lang::En,
        locale: "en_US.UTF-8",
        keyboard: ("us", ""),
        zone: "America/New_York",
        greeting: "Hello",
        tongue: None,
        note: "",
    },
    Language {
        name: "Deutsch",
        speaks: Lang::En,
        locale: "de_DE.UTF-8",
        keyboard: ("de", ""),
        zone: "Europe/Berlin",
        greeting: "Hallo",
        tongue: Some("de"),
        note: "Deine Programme sprechen später Deutsch, Hales eigene noch Englisch.",
    },
    Language {
        name: "Français",
        speaks: Lang::En,
        locale: "fr_FR.UTF-8",
        keyboard: ("fr", ""),
        zone: "Europe/Paris",
        greeting: "Bonjour",
        tongue: Some("fr"),
        note: "Plus tard, tes applications parleront français, celles de Hale encore anglais.",
    },
    Language {
        name: "Español",
        speaks: Lang::En,
        locale: "es_ES.UTF-8",
        keyboard: ("es", ""),
        zone: "Europe/Madrid",
        greeting: "Hola",
        tongue: Some("es"),
        note: "Después, tus aplicaciones hablarán español; las propias de Hale, todavía inglés.",
    },
    Language {
        name: "Azərbaycanca",
        speaks: Lang::En,
        locale: "az_AZ.UTF-8",
        keyboard: ("az", ""),
        zone: "Asia/Baku",
        greeting: "Salam",
        tongue: Some("az"),
        note: "Sonra proqramların azərbaycanca, Hale-nin öz proqramları hələlik ingiliscə danışacaq.",
    },
];

impl Language {
    /// The keyboard that usually goes with it.
    #[must_use]
    pub fn keyboard(&self) -> usize {
        KEYBOARDS.iter().position(|k| (k.layout, k.variant) == self.keyboard).unwrap_or(0)
    }
}

/// A keyboard layout as xkb knows it, with its name.
pub struct Keyboard {
    pub layout: &'static str,
    pub variant: &'static str,
    tr: &'static str,
    en: &'static str,
}

const fn key(
    layout: &'static str,
    variant: &'static str,
    tr: &'static str,
    en: &'static str,
) -> Keyboard {
    Keyboard { layout, variant, tr, en }
}

/// The most common ones first, then by name. Only those with Latin letters: with another one alone,
/// nobody could write the name of the account or the password of the disk. A second layout can be
/// added in the settings of the new system.
pub const KEYBOARDS: [Keyboard; 57] = [
    key("tr", "", "Türkçe Q", "Turkish Q"),
    key("tr", "f", "Türkçe F", "Turkish F"),
    key("us", "", "İngilizce (ABD)", "English (US)"),
    key("gb", "", "İngilizce (Birleşik Krallık)", "English (UK)"),
    key("de", "", "Almanca", "German"),
    key("fr", "", "Fransızca (AZERTY)", "French (AZERTY)"),
    key("es", "", "İspanyolca", "Spanish"),
    key("az", "", "Azerbaycanca", "Azerbaijani"),
    key("us", "intl", "İngilizce (ABD, uluslararası)", "English (US, international)"),
    key("us", "altgr-intl", "İngilizce (ABD, AltGr ile)", "English (US, with AltGr)"),
    key("us", "dvorak", "İngilizce (Dvorak)", "English (Dvorak)"),
    key("us", "colemak", "İngilizce (Colemak)", "English (Colemak)"),
    key("us", "mac", "İngilizce (Mac)", "English (Mac)"),
    key("ie", "", "İngilizce (İrlanda)", "English (Ireland)"),
    key("tr", "alt", "Türkçe (Alt-Q)", "Turkish (Alt-Q)"),
    key("tr", "ku", "Kürtçe (Latin Q)", "Kurdish (Latin Q)"),
    key("tr", "ku_f", "Kürtçe (F)", "Kurdish (F)"),
    key("de", "nodeadkeys", "Almanca (ölü tuşsuz)", "German (no dead keys)"),
    key("de", "mac", "Almanca (Mac)", "German (Mac)"),
    key("de", "neo", "Almanca (Neo 2)", "German (Neo 2)"),
    key("at", "", "Almanca (Avusturya)", "German (Austria)"),
    key("ch", "", "Almanca (İsviçre)", "German (Switzerland)"),
    key("ch", "fr", "Fransızca (İsviçre)", "French (Switzerland)"),
    key("fr", "oss", "Fransızca (seçenekli)", "French (alternative)"),
    key("fr", "bepo", "Fransızca (BÉPO)", "French (BÉPO)"),
    key("fr", "mac", "Fransızca (Mac)", "French (Mac)"),
    key("be", "", "Belçika", "Belgian"),
    key("ca", "", "Fransızca (Kanada)", "French (Canada)"),
    key("ca", "multix", "Kanada (CSA)", "Canadian (CSA)"),
    key("latam", "", "İspanyolca (Latin Amerika)", "Spanish (Latin America)"),
    key("al", "", "Arnavutça", "Albanian"),
    key("ba", "", "Boşnakça", "Bosnian"),
    key("cz", "", "Çekçe", "Czech"),
    key("dk", "", "Danca", "Danish"),
    key("ee", "", "Estonca", "Estonian"),
    key("nl", "", "Felemenkçe", "Dutch"),
    key("fi", "", "Fince", "Finnish"),
    key("hr", "", "Hırvatça", "Croatian"),
    key("se", "", "İsveççe", "Swedish"),
    key("it", "", "İtalyanca", "Italian"),
    key("is", "", "İzlandaca", "Icelandic"),
    key("jp", "", "Japonca", "Japanese"),
    key("kz", "latin", "Kazakça (Latin)", "Kazakh (Latin)"),
    key("kr", "", "Korece", "Korean"),
    key("lv", "", "Letonca", "Latvian"),
    key("pl", "", "Lehçe", "Polish"),
    key("lt", "", "Litvanca", "Lithuanian"),
    key("hu", "", "Macarca", "Hungarian"),
    key("no", "", "Norveççe", "Norwegian"),
    key("uz", "latin", "Özbekçe (Latin)", "Uzbek (Latin)"),
    key("pt", "", "Portekizce", "Portuguese"),
    key("br", "", "Portekizce (Brezilya)", "Portuguese (Brazil)"),
    key("ro", "", "Rumence", "Romanian"),
    key("rs", "latin", "Sırpça (Latin)", "Serbian (Latin)"),
    key("sk", "", "Slovakça", "Slovak"),
    key("si", "", "Slovence", "Slovenian"),
    key("tm", "", "Türkmence", "Turkmen"),
];

impl Keyboard {
    #[must_use]
    pub fn name(&self) -> Words {
        t(self.tr, self.en)
    }

    /// How well it fits what somebody typed, 0 is best. `search` is folded already.
    #[must_use]
    pub fn rank(&self, search: &str) -> Option<u8> {
        if search.is_empty() || self.layout == search {
            return Some(0);
        }
        rank([&fold(self.tr), &fold(self.en)], search)
    }
}

/// A beginning is better than a word further on, and that is better than the middle of a word.
fn rank<'a>(names: impl IntoIterator<Item = &'a String>, search: &str) -> Option<u8> {
    let of = |name: &String| {
        if name.starts_with(search) {
            return Some(0);
        }
        let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        if words.any(|w| w.starts_with(search)) || name.contains(&format!(" {search}")) {
            return Some(1);
        }
        name.contains(search).then_some(2)
    };
    names.into_iter().filter_map(of).min()
}

/// A place whose clock the computer can follow.
pub struct Zone {
    /// As the system knows it: `Europe/Istanbul`.
    pub id: &'static str,
    pub city: Words,
    pub country: Words,
    /// Everything it can be found by, folded: the names of the city, then the rest.
    search: [String; 3],
}

const TABLE: &str = include_str!("../data/zones.txt");

/// All places, those of the first pages' languages first.
#[must_use]
pub fn zones() -> Vec<Zone> {
    TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('|');
            let (id, city_tr, country_tr) = (fields.next()?, fields.next()?, fields.next()?);
            let (city_en, country_en, more) = (fields.next()?, fields.next()?, fields.next()?);
            let search =
                [fold(city_tr), fold(city_en), fold(&[country_tr, country_en, more, id].join(" "))];
            Some(Zone { id, city: t(city_tr, city_en), country: t(country_tr, country_en), search })
        })
        .collect()
}

impl Zone {
    /// How well it fits what somebody typed, 0 is best. `search` is folded already.
    #[must_use]
    pub fn rank(&self, search: &str) -> Option<u8> {
        if search.is_empty() {
            return Some(0);
        }
        let [tr, en, more] = &self.search;
        let best =
            rank([tr, en], search).into_iter().chain(rank([more], search).map(|r| r.max(1))).min();
        // “paris fransa” names two things at once.
        best.or_else(|| {
            let all =
                search.split_whitespace().all(|word| self.search.iter().any(|s| s.contains(word)));
            all.then_some(3)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    #[test]
    fn every_language_has_a_keyboard_and_a_place() {
        let zones = zones();
        for language in &LANGUAGES {
            let keyboard = &KEYBOARDS[language.keyboard()];
            assert_eq!((keyboard.layout, keyboard.variant), language.keyboard, "{}", language.name);
            assert!(zones.iter().any(|z| z.id == language.zone), "{}", language.name);
            assert_eq!(language.note.is_empty(), ["Türkçe", "English"].contains(&language.name));
        }
    }

    #[test]
    fn nothing_is_listed_twice() {
        let zones = zones();
        assert_eq!(
            zones.len(),
            TABLE.lines().filter(|l| !l.starts_with('#')).count(),
            "a line is broken"
        );
        assert_eq!(zones.iter().map(|z| z.id).collect::<BTreeSet<_>>().len(), zones.len());
        assert_eq!(
            KEYBOARDS.iter().map(|k| (k.layout, k.variant)).collect::<BTreeSet<_>>().len(),
            KEYBOARDS.len()
        );
    }

    #[test]
    fn places_are_found_by_what_people_type() {
        let zones = zones();
        let find = |text: &str| {
            let search = fold(text);
            let mut found: Vec<_> =
                zones.iter().filter_map(|z| Some((z.rank(&search)?, z.id))).collect();
            found.sort_by_key(|f| f.0);
            found.into_iter().map(|f| f.1).collect::<Vec<_>>()
        };
        assert_eq!(find("izmir"), ["Europe/Istanbul"]);
        assert_eq!(find("Türkiye")[0], "Europe/Istanbul");
        assert_eq!(find("münih"), ["Europe/Berlin"]);
        assert_eq!(find("new y")[0], "America/New_York");
        assert_eq!(find("alma")[..2], ["Asia/Almaty", "Europe/Berlin"]);
        assert_eq!(find("paris fransa"), ["Europe/Paris"]);
        for (typed, zone) in [
            ("Mailand", "Rome"),
            ("Lissabon", "Lisbon"),
            ("Londres", "London"),
            ("Allemagne", "Berlin"),
        ] {
            assert!(find(typed)[0].ends_with(zone), "{typed}");
        }
        assert!(find("atlantis").is_empty());
    }

    /// The names have to exist where they are used. Both lists are on every Linux with a desktop.
    #[test]
    fn the_system_knows_every_zone_and_keyboard() {
        let base = Path::new("/usr/share/zoneinfo");
        if base.join("Europe/Istanbul").exists() {
            for zone in zones() {
                assert!(base.join(zone.id).is_file(), "{}", zone.id);
            }
        }
        let Ok(rules) = std::fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst") else {
            return;
        };
        for k in &KEYBOARDS {
            let known = rules.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).any(|w| {
                if k.variant.is_empty() {
                    w.first() == Some(&k.layout)
                } else {
                    w.first() == Some(&k.variant)
                        && w.get(1).and_then(|l| l.strip_suffix(':')) == Some(k.layout)
                }
            });
            assert!(known, "{} {}", k.layout, k.variant);
        }
    }
}
