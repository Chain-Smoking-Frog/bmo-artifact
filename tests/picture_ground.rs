//! A picture laid on white wherever its transparency would be lost (`docs/artifact.md`, "Where a person reads
//! it"). Carried from picture-ground.test.ts.

use std::io::Cursor;

use bmo_artifact::documents::ground::card_picture;
use image::{ImageFormat, Rgba, RgbaImage};

// A diagram as a search keeps one, in blocks a JPEG keeps apart: a transparent ground, a black stroke and a
// half-transparent black as an anti-aliased edge has, each eight pixels square.
fn diagram() -> Vec<u8> {
  let drawn = RgbaImage::from_fn(24, 8, |x, _| Rgba([0, 0, 0, [0, 255, 128][(x / 8) as usize]]));

  png(&drawn)
}

fn png(drawn: &RgbaImage) -> Vec<u8> {
  let mut bytes = Cursor::new(Vec::new());

  drawn.write_to(&mut bytes, ImageFormat::Png).unwrap();
  bytes.into_inner()
}

fn grey_at(bytes: &[u8], x: u32, y: u32) -> [u8; 3] {
  image::load_from_memory(bytes).unwrap().to_rgb8().get_pixel(x, y).0
}

// What JPEG fills transparency with when nothing is said is black, which is what left a diagram's black
// lines black on black in a room.
#[test]
fn turns_the_transparent_ground_white_keeps_the_stroke_black_and_blends_the_soft_edge() {
  let jpeg = card_picture(&diagram()).unwrap();

  assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
  assert!(grey_at(&jpeg, 4, 4).iter().all(|value| *value > 245));
  assert!(grey_at(&jpeg, 12, 4).iter().all(|value| *value < 10));
  assert!(grey_at(&jpeg, 20, 4).iter().all(|value| *value > 100 && *value < 160));
}
