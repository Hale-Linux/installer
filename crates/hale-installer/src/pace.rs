//! The remaining time as a calm person would tell it: in minutes, and never more than a moment
//! ago. When the estimate rises, "a few minutes" is the honest answer.

use hale_ui::{Words, t};

/// The first estimates of the engine jump; nobody sees them. In milliseconds.
const SETTLE: f64 = 12_000.0;
/// A higher estimate has to last this long to be believed.
const DOUBT: f64 = 15_000.0;
/// From here on "a few minutes" would be a lie.
const LONG: u64 = 15;

#[derive(Clone, Debug, Default)]
pub struct Pace {
    first: Option<f64>,
    /// Whole minutes, as shown last.
    minutes: Option<u64>,
    /// Since when the estimate is higher than what is shown.
    higher: Option<f64>,
    unsure: bool,
    /// The newest estimate that counts.
    latest: u64,
}

impl Pace {
    /// A new estimate in seconds; 0 when the engine does not know.
    pub fn tell(&mut self, now: f64, seconds: u64) {
        if seconds == 0 {
            return;
        }
        let first = *self.first.get_or_insert(now);
        if now - first < SETTLE {
            return;
        }
        let minutes = seconds.div_ceil(60);
        self.latest = minutes;
        match self.minutes {
            Some(shown) if minutes > shown => {
                let since = *self.higher.get_or_insert(now);
                self.unsure |= now - since > DOUBT;
            }
            _ => {
                self.minutes = Some(minutes);
                self.higher = None;
                self.unsure = false;
            }
        }
    }

    /// What to show.
    #[must_use]
    pub fn words(&self) -> Words {
        match self.minutes {
            Some(1) if !self.unsure => t("Bir dakikadan az kaldı", "Less than a minute left"),
            Some(minutes) if !self.unsure => t(
                format!("Yaklaşık {minutes} dakika kaldı"),
                format!("About {minutes} minutes left"),
            ),
            _ if self.latest > LONG => {
                t("Uzun sürecek gibi, bağlantı yavaş", "This may take long, the connection is slow")
            }
            _ => t("Birkaç dakika sürer", "This takes a few minutes"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tell(pace: &mut Pace, times: &[(f64, u64)]) -> Vec<String> {
        let mut said = Vec::new();
        for (seconds, eta) in times {
            pace.tell(seconds * 1000.0, *eta);
            let words = pace.words().tr.into_owned();
            if said.last() != Some(&words) {
                said.push(words);
            }
        }
        said
    }

    #[test]
    fn the_first_guesses_stay_hidden() {
        let said = tell(
            &mut Pace::default(),
            &[(0.0, 0), (1.0, 2700), (4.0, 900), (9.0, 400), (14.0, 280), (50.0, 200)],
        );
        assert_eq!(
            said,
            ["Birkaç dakika sürer", "Yaklaşık 5 dakika kaldı", "Yaklaşık 4 dakika kaldı"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<_>>()[..]
        );
    }

    #[test]
    fn it_never_rises() {
        let mut pace = Pace::default();
        let said = tell(
            &mut pace,
            &[
                (0.0, 300),
                (13.0, 170),
                (20.0, 230),
                (25.0, 175),
                (30.0, 260),
                (40.0, 280),
                (50.0, 270),
                (70.0, 119),
                (90.0, 40),
            ],
        );
        assert_eq!(
            said,
            [
                "Birkaç dakika sürer",
                "Yaklaşık 3 dakika kaldı",
                "Birkaç dakika sürer",
                "Yaklaşık 2 dakika kaldı",
                "Bir dakikadan az kaldı"
            ]
        );
    }

    #[test]
    fn a_slow_connection_is_not_called_a_few_minutes() {
        let said =
            tell(&mut Pace::default(), &[(0.0, 300), (13.0, 300), (30.0, 3000), (50.0, 3200)]);
        assert_eq!(said.last().unwrap(), "Uzun sürecek gibi, bağlantı yavaş");
    }
}
