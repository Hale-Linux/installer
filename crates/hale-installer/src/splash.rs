//! The last picture of the start screen. The installer begins with it, so the monitor changes hands
//! without a dark moment; then its ring grows into the one the pages take place in.
//!
//! The start screen (repository `boot`, `internal/splash`) ends with the closed ring on a short line,
//! a little above the middle, in front of an even sky.

use std::cell::RefCell;
use std::rc::Rc;

use hale_ui::prelude::*;
use hale_ui::tokens::MOTION_SLOW;

use crate::pages::stage::Ground;
use hale_ui::{Id, Picture, picture};

/// The sky at its upper and its lower edge, and the two colours of the weak glow around the ring.
const SKY: [[f32; 3]; 2] = [[25.35, 26.93, 30.09], [31.03, 32.84, 36.44]];
const WARM: [f32; 3] = [201.0, 160.0, 107.0];
const COOL: [f32; 3] = [154.0, 160.0, 168.0];

/// Where everything is, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// The box around the ring, and the weight of its line.
    left: f32,
    size: f32,
    weight: f32,
    /// The ring stands on this row: the upper edge of the line.
    ground: f32,
    /// Left edge, width and height of the line.
    line: [f32; 3],
}

impl Place {
    fn of(width: f32, height: f32) -> Self {
        let factor: f32 = match height {
            h if h < 880.0 => 0.8,
            h if h < 1330.0 => 1.0,
            h if h < 1700.0 => 1.4,
            _ => 2.0,
        };
        let size = ((120.0 * factor).round() / 2.0).floor() * 2.0 + 1.0;
        let half = (size / 2.0).floor();
        let (middle, long) = ((width / 2.0).floor(), (460.0 * factor).round());
        Self {
            left: middle - half,
            size,
            weight: 3.0 * factor,
            ground: (height * 0.47).floor() + half + 1.0,
            line: [(middle - long / 2.0 + 0.5).floor(), long, (2.0 * factor).round().max(2.0)],
        }
    }
}

/// The picture for the monitor it was last drawn for, as long as it is needed.
#[derive(Default)]
pub struct Splash(RefCell<Option<Rc<Picture>>>);

impl Splash {
    /// Lies over the first page and fades. Nothing when it is gone, or when nothing may move.
    pub fn over(&self, env: &Env) -> Option<Node<crate::app::Msg>> {
        let gone = env.ease(Id::new("splash"), 0.0, 1.0, 2.5 * MOTION_SLOW);
        if gone >= 1.0 {
            self.0.take();
            return None;
        }
        let px = |v: f32| (v * env.scale).round();
        let (width, height) = (px(env.width), px(env.height));
        let place = Place::of(width, height);
        let mut kept = self.0.borrow_mut();
        let fits = |p: &Rc<Picture>| (p.width(), p.height()) == (width as u32, height as u32);
        if !kept.as_ref().is_some_and(fits) {
            let ink = Mood::Night.palette().text;
            let ink = [ink.r, ink.g, ink.b].map(f32::from);
            *kept = paint(width as usize, height as usize, &place, ink).map(Rc::new);
        }
        let at = |v: f32| v / env.scale;
        // The start screen is always dark, whatever the pages below it look like.
        let ink = Ink::Raw(Mood::Night.palette().ring);
        // Its ring becomes the great one of the pages, and only then it gives way.
        let ground = Ground::of(env);
        let between = |from: f32, to: f32| from + (to - from) * gone;
        let size = between(at(place.size), 2.0 * ground.radius);
        let left = between(at(place.left), env.width / 2.0 - ground.radius);
        let top = between(at(place.ground - place.size), ground.line - 2.0 * ground.radius);
        let ring = ring(RingState::Idle)
            .size(size)
            .stroke(between(at(place.weight), ground.weight))
            .ink(ink);
        let ring = stack([ring.into()]).pad_each(left, top, 0.0, 0.0);
        let sky = picture(kept.as_ref()?).opacity((1.0 - 1.6 * gone).max(0.0));
        Some(stack([sky, ring.opacity((3.0 * (1.0 - gone)).min(1.0))]).fill())
    }
}

fn mix(from: [f32; 3], to: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Everything but the ring.
fn paint(width: usize, height: usize, place: &Place, ink: [f32; 3]) -> Option<Picture> {
    let radius = place.size / 2.0;
    let (cx, cy) = (place.left + radius, place.ground - radius);
    // The glow of the start screen is a picture of twice the box that holds the ring.
    let edge = place.size + 2.0 * (place.weight * 3.0).round() + 0.5;
    let [left, long, thick] = place.line;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let sky = mix(SKY[0], SKY[1], y as f32 / (height.max(2) - 1) as f32);
        let dy = y as f32 + 0.5 - cy;
        let on_line = (y as f32) >= place.ground && (y as f32) < place.ground + thick;
        for x in 0..width {
            let dx = x as f32 + 0.5 - cx;
            let mut color = sky;
            if dx.abs() < edge && dy.abs() < edge {
                let (light, warm) = glow(dx, dy, radius, edge);
                color = mix(color, mix(COOL, WARM, warm), light);
            }
            let along = (x as f32 + 0.5 - left) / long;
            if on_line && (0.0..=1.0).contains(&along) {
                let light = 0.92 * soft((1.0 - (2.0 * along - 1.0).abs()) / 0.6);
                color = mix(color, ink, light);
            }
            // Fine noise hides the steps of eight bits, which would be stripes in a dark sky.
            let noise = (52.982_918
                * (0.067_110_56 * (x as f32 + 0.5) + 0.005_837_15 * (y as f32 + 0.5)).fract())
            .fract();
            rgba.extend(color.map(|c| (c + noise).clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
    }
    Picture::from_rgba(width as u32, height as u32, &rgba)
}

/// How strong the glow is at a distance from the middle of the ring, and how warm.
fn glow(dx: f32, dy: f32, radius: f32, edge: f32) -> (f32, f32) {
    let distance = dx.hypot(dy);
    let far = distance - radius;
    if far <= -0.25 * radius || distance >= edge {
        return (0.0, 0.0);
    }
    let lit = 0.5 + 0.5 * (dy.atan2(dx) + 125_f32.to_radians()).cos();
    let mut light = 0.16
        * (0.3 + 0.7 * lit)
        * (-far.abs() / (0.2 * radius)).exp()
        * soft((edge - distance) / (0.6 * edge));
    if far < 0.0 {
        light *= (far / (0.05 * radius)).exp();
    }
    (light, (-far.max(0.0) / (0.12 * radius)).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_where_the_start_screen_ends() {
        // The numbers of its script for 1024x768, 1920x1080, 2560x1440 and 3840x2160.
        for (width, height, size, left, ground, line) in [
            (1024.0, 768.0, 97.0, 464.0, 409.0, [328.0, 368.0, 2.0]),
            (1920.0, 1080.0, 121.0, 900.0, 568.0, [730.0, 460.0, 2.0]),
            (2560.0, 1440.0, 169.0, 1196.0, 761.0, [958.0, 644.0, 3.0]),
            (3840.0, 2160.0, 241.0, 1800.0, 1136.0, [1460.0, 920.0, 4.0]),
        ] {
            let place = Place::of(width, height);
            assert_eq!((place.size, place.left, place.ground), (size, left, ground));
            assert_eq!(place.line, line, "{width}");
        }
    }
}
