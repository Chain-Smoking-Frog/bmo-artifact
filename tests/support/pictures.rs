//! The pictures the tests make, as PNG bytes.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// `drawn` written as a PNG.
pub fn png_of(drawn: impl Into<DynamicImage>) -> Vec<u8> {
  let mut bytes = Cursor::new(Vec::new());

  drawn.into().write_to(&mut bytes, ImageFormat::Png).expect("a png is written");
  bytes.into_inner()
}

/// A PNG of one colour.
pub fn png(width: u32, height: u32, [red, green, blue]: [u8; 3]) -> Vec<u8> {
  png_of(RgbaImage::from_pixel(width, height, Rgba([red, green, blue, 255])))
}
