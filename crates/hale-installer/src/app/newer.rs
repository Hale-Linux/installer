//! Which system is installed: the newest one from the internet, or the one the medium carries.

use hale_ui::Cx;

use super::{Installer, Msg};
use crate::world::{Image, Newest};

/// A medium that carries the system asks whether the internet has a newer one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Newer {
    /// Nobody asked yet, or there was no internet.
    Unasked,
    Asking,
    Answered(Newest),
}

/// How often to ask when nobody can tell: the network may only just have come up.
const QUESTIONS: u8 = 3;
/// Two clicks within this time are one, in milliseconds.
const DOUBLE_CLICK: f64 = 400.0;

impl Installer {
    /// The system that is installed: the newer one if there is one, unless the medium is wanted.
    #[must_use]
    pub fn chosen_image(&self) -> &Image {
        match &self.newer {
            Newer::Answered(Newest::Newer { image, .. }) if !self.medium => image,
            _ => &self.image,
        }
    }

    /// Asks for a newer system as soon as there is internet; nobody waits for the answer.
    pub(super) fn seek_newer(&mut self, cx: &Cx<Msg>) {
        let open = matches!(self.newer, Newer::Unasked | Newer::Answered(Newest::Unknown));
        if !open || !self.image.is_here() || !self.net.is_online() || self.asked == QUESTIONS {
            return;
        }
        self.asked += 1;
        self.newer = Newer::Asking;
        let image = self.image.clone();
        self.ask(cx, Msg::Newest(Newest::Unknown), move |world| Msg::Newest(world.newest(&image)));
    }

    /// Somebody wants the one of the medium, or the newer one after all. The link names the other
    /// one as soon as it was pressed, so the rest of a double click would take the choice back.
    pub(super) fn choose(&mut self, medium: bool, cx: &mut Cx<Msg>) {
        if cx.now() - self.chosen > DOUBLE_CLICK {
            (self.medium, self.chosen) = (medium, cx.now());
        }
        cx.unfocus();
    }

    /// The installation failed. Whatever stopped the newer system would stop it again and again, so
    /// the next try takes the one of the medium; the summary offers the newer one all the same. A
    /// disk that was gone or in use is not the fault of a system that was not even begun.
    pub(super) fn try_the_medium_next(&mut self) {
        let tried = !self.work.here && !self.work.failed_early();
        self.medium |= self.image.is_here() && tried;
    }
}
