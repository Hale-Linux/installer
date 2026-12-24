//! The first pictures: from the end of the start screen to the first page.

mod common;

use std::sync::Arc;

use common::*;
use hale_installer::app::Installer;
use hale_ui::headless::Stage;
use hale_ui::{Lang, Options};

const WIDTH: usize = 1024;

/// How bright a pixel is, 0 to 255.
fn light(stage: &Stage<Installer>, x: usize, y: usize) -> u32 {
    let [_, r, g, b] = stage.pixels()[y * WIDTH + x].to_be_bytes().map(u32::from);
    (r + g + b) / 3
}

/// For somebody who wants to look at it.
fn save(stage: &Stage<Installer>, name: &str) {
    if let Some(folder) = std::env::var_os("HALE_UI_OUT") {
        std::fs::create_dir_all(&folder).unwrap();
        stage.save(std::path::Path::new(&folder).join(name).with_extension("png")).unwrap();
    }
}

#[test]
fn it_begins_with_the_last_picture_of_the_start_screen() {
    let world = Arc::new(Play::new(laptop(vec![empty_disk()])));
    let app = Installer::new(world, nowhere(), Lang::Tr);
    let mut stage = Stage::new(app, WIDTH as u32, 768, 1.0, Options::default());
    save(&stage, "00-splash-0");
    // The ring stands at 464 to 560, 312 to 408, on the line at 409.
    for (x, y) in [(512, 313), (512, 407), (465, 360), (559, 360), (512, 409), (512, 410)] {
        assert!(light(&stage, x, y) > 150, "{x} {y}: {}", light(&stage, x, y));
    }
    // Everything else is the dark sky: no word, no other line.
    for (x, y) in [(10, 10), (100, 409), (512, 360), (600, 330), (512, 700), (1000, 760)] {
        assert!((24..45).contains(&light(&stage, x, y)), "{x} {y}: {}", light(&stage, x, y));
    }
    assert!(stage.shows("Hangi dili konuşuyorsun?"), "the page is there already, below");
    let first = stage.pixels().to_vec();
    stage.advance(100.0);
    assert_ne!(stage.pixels(), first, "it begins to move at once");
    save(&stage, "00-splash-1");
    stage.advance(100.0);
    save(&stage, "00-splash-2");
    // Then it is gone, and what is left is the page as it always looks.
    stage.advance(2_000.0);
    let mut plain = Scene::small(Play::new(laptop(vec![empty_disk()])));
    plain.stage.advance(2_000.0);
    assert_eq!(stage.pixels(), plain.stage.pixels());
    let after = stage.pixels().to_vec();
    stage.advance(5_000.0);
    assert_eq!(stage.pixels(), after, "nothing moves at rest");
}
