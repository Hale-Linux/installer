//! Dark, light, or by the hour? The installer itself follows at once, and so does the desktop later.

use std::cell::RefCell;
use std::rc::Rc;

use hale_ui::prelude::*;
use hale_ui::tokens::{LINE_FOCUS, LINE_HAIRLINE, RADIUS};
use hale_ui::{Halo, Picture, day_sky_around, night_sky_around, picture, pressable};

use super::stage::{Foot, open, title};
use crate::app::{Installer, Msg as All};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Night,
    Day,
    /// Light from seven to seven, by the clock of the chosen place.
    Auto,
}

impl Look {
    pub const ALL: [Self; 3] = [Self::Night, Self::Day, Self::Auto];

    /// What the plan calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Night => "night",
            Self::Day => "day",
            Self::Auto => "auto",
        }
    }

    #[must_use]
    pub fn words(self) -> Words {
        match self {
            Self::Night => t("Gece", "Night"),
            Self::Day => t("Gündüz", "Day"),
            Self::Auto => t("Saate göre", "By time of day"),
        }
    }

    fn told(self) -> Words {
        match self {
            Self::Night => t(
                "Koyu ve sakin. Gözü yormaz, akşamları iyi gelir.",
                "Dark and calm, easy on the eyes in the evening.",
            ),
            Self::Day => t(
                "Açık ve ferah. Aydınlık bir odada en rahatı.",
                "Light and airy, at its best in a bright room.",
            ),
            Self::Auto => {
                t("Gündüz açık, akşam olunca koyu.", "Light during the day, dark in the evening.")
            }
        }
    }

    /// How the pages look now. Without a clock `Auto` is dark.
    #[must_use]
    pub fn mood(self, clock: Option<&str>) -> Mood {
        let hour = clock.and_then(|time| time.get(..2)?.parse::<u8>().ok());
        match self {
            Self::Day => Mood::Day,
            Self::Auto if hour.is_some_and(|hour| (7..19).contains(&hour)) => Mood::Day,
            _ => Mood::Night,
        }
    }

    /// The one `steps` further on, without going round.
    #[must_use]
    pub fn beside(self, steps: i8) -> Self {
        let at = Self::ALL.iter().position(|look| *look == self).unwrap_or(0) as i8;
        Self::ALL[(at + steps).clamp(0, 2) as usize]
    }
}

/// The small skies on the cards, for the scale they were painted for.
#[derive(Default)]
pub struct Cards(RefCell<Option<(u32, [Rc<Picture>; 4])>>);

impl Cards {
    /// Night, day, and the two halves of both.
    fn of(&self, scale: f32, width: f32, height: f32) -> [Rc<Picture>; 4] {
        let px = |v: f32| (v * scale).round() as u32;
        let (w, h) = (px(width), px(height));
        let mut kept = self.0.borrow_mut();
        if let Some((_, all)) = kept.as_ref().filter(|(of, _)| *of == w) {
            return all.clone();
        }
        let r = height * 0.36 * scale;
        let halo = |x: f32| Halo { x: x * scale, y: height * scale * 0.86 - r, r };
        let all = [
            night_sky_around(w, h, halo(width / 2.0)),
            day_sky_around(w, h, halo(width / 2.0)),
            night_sky_around(w / 2, h, halo(width / 2.0)),
            day_sky_around(w - w / 2, h, halo(0.0)),
        ]
        .map(Rc::new);
        *kept = Some((w, all.clone()));
        all
    }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let ground = super::stage::Ground::of(env);
    let gap = env.pick(16.0, 24.0);
    let width = ((ground.inside() - 2.0 * gap) / 3.0).floor();
    let height = (width * 0.74).round();
    let skies = app.cards.of(env.scale, width, height);
    let cards = Look::ALL.map(|look| card(look, app.look, &skies, width, height, env));
    let body = col![
        title(
            env,
            t("Nasıl görünsün?", "How should it look?"),
            t("Sonra istediğin an değiştirebilirsin.", "You can change it whenever you like.")
        ),
        row(cards).gap(gap).items(Align::Start),
        text(app.look.told()).size(env.pick(15.0, 18.0)).center().width(FILL),
    ]
    .gap(env.pick(28.0, 44.0));
    open(app, env, Foot::new(app, action(t("Devam", "Continue"), All::Next)), body)
}

fn card(
    look: Look,
    now: Look,
    skies: &[Rc<Picture>; 4],
    width: f32,
    height: f32,
    env: &Env,
) -> Node<All> {
    let [night, day, dusk, noon] = skies;
    let sky: Node<All> = match look {
        Look::Night => picture(night),
        Look::Day => picture(day),
        Look::Auto => row([picture(dusk), picture(noon)]),
    };
    let size = (height * 0.72).round();
    let palette = |mood: Mood| Ink::Raw(mood.palette().ring);
    let ink = palette(if look == Look::Day { Mood::Day } else { Mood::Night });
    let small = ring(RingState::Idle).size(size).stroke(env.pick(1.6, 2.2)).ink(ink);
    let small =
        stack([small.into()]).pad_each((width - size) / 2.0, height * 0.86 - size, 0.0, 0.0);
    let chosen = look == now;
    let id = format!("look-{}", look.name());
    pressable(id.as_str(), Some(All::Dress(look)), move |touched| {
        let (ink, line) = match (chosen, touched.focused || touched.hovered) {
            (true, _) => (Ink::Accent, LINE_FOCUS),
            (_, true) => (Ink::Border, LINE_FOCUS),
            _ => (Ink::Hairline, LINE_HAIRLINE),
        };
        let edge = space().fill().radius(RADIUS).edge(ink, [line; 4]);
        let words = text(look.words()).size(16.0).center().width(FILL);
        let words = if chosen { words } else { words.opacity(0.8) };
        col![stack([sky, small, edge]).width(width).height(height), words].gap(10.0).width(width)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_the_hour_it_is_light_from_seven_to_seven() {
        for (clock, mood) in [
            (Some("06:59"), Mood::Night),
            (Some("07:00"), Mood::Day),
            (Some("18:59"), Mood::Day),
            (Some("19:00"), Mood::Night),
            (Some("?"), Mood::Night),
            (None, Mood::Night),
        ] {
            assert_eq!(Look::Auto.mood(clock), mood, "{clock:?}");
        }
        assert_eq!(Look::Day.mood(Some("23:00")), Mood::Day);
        assert_eq!(Look::Night.mood(Some("12:00")), Mood::Night);
    }

    #[test]
    fn the_arrows_stop_at_the_ends() {
        assert_eq!(Look::Night.beside(-1), Look::Night);
        assert_eq!(Look::Night.beside(1), Look::Day);
        assert_eq!(Look::Auto.beside(1), Look::Auto);
    }
}
