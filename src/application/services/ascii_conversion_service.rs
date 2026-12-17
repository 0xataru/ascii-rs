use super::glyph_shapes::GLYPHS;
use crate::domain::{entities::ImageData, value_objects::ConversionConfig};
use image::{imageops, DynamicImage, GrayImage, ImageDecoder, ImageError, ImageReader, Luma};
use std::io::Cursor;
use thiserror::Error;

const MAX_ROWS: f32 = 2000.0;
const TILES: u32 = 8;
const CLIP_LIMIT: f32 = 3.0;
const BLACK_POINT: f32 = 0.14;
const GAMMA: f32 = 1.3;

#[derive(Error, Debug)]
pub enum ConversionError {
    #[error("Failed to decode image: {0}")]
    ImageDecodeError(#[from] image::ImageError),
    #[error("Invalid image data")]
    InvalidImageData,
}

/// Service for converting images to ASCII art
pub struct AsciiConversionService;

impl AsciiConversionService {
    /// Create a new ASCII conversion service
    pub fn new() -> Self {
        Self
    }

    /// Convert image data to ASCII art
    pub async fn convert_to_ascii(
        &self,
        image_data: &ImageData,
        config: &ConversionConfig,
    ) -> Result<String, ConversionError> {
        Ok(draw(&decode_upright(&image_data.data)?, config.width))
    }
}

impl Default for AsciiConversionService {
    fn default() -> Self {
        Self::new()
    }
}

fn decode_upright(data: &[u8]) -> Result<DynamicImage, ImageError> {
    let mut decoder = ImageReader::new(Cursor::new(data))
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn draw(img: &DynamicImage, width: u32) -> String {
    let aspect_ratio = img.height() as f32 / img.width() as f32;
    let rows = (width as f32 * aspect_ratio / 2.0)
        .round()
        .clamp(1.0, MAX_ROWS) as u32;

    let gray = flatten(&img.thumbnail_exact(width * 2, rows * 4));
    let balanced = equalize_locally(&stretch_levels(&gray));
    let mut toned = imageops::unsharpen(&balanced, 2.0, 0);
    for Luma([value]) in toned.pixels_mut() {
        let light = (*value as f32 / 255.0 - BLACK_POINT).max(0.0) / (1.0 - BLACK_POINT);
        *value = (light.powf(GAMMA) * 255.0) as u8;
    }

    (0..rows)
        .map(|row| {
            (0..width)
                .map(|col| closest_glyph(&toned, col, row))
                .collect()
        })
        .collect::<Vec<String>>()
        .join("\n")
}

fn flatten(img: &DynamicImage) -> GrayImage {
    let img = img.to_luma_alpha8();
    let (light, opacity) = img.pixels().fold((0, 0), |(light, opacity), pixel| {
        let [value, alpha] = pixel.0.map(u64::from);
        (light + value * alpha, opacity + alpha)
    });
    let backdrop = if light < opacity * 128 { 255 } else { 0 };

    GrayImage::from_fn(img.width(), img.height(), |x, y| {
        let [value, alpha] = img.get_pixel(x, y).0.map(u32::from);
        Luma([((value * alpha + backdrop * (255 - alpha)) / 255) as u8])
    })
}

fn stretch_levels(gray: &GrayImage) -> GrayImage {
    let mut sorted = gray.as_raw().clone();
    sorted.sort_unstable();
    let low = sorted[sorted.len() / 100].min(64) as f32;
    let high = sorted[sorted.len() * 99 / 100].max(192) as f32;

    GrayImage::from_fn(gray.width(), gray.height(), |x, y| {
        let value = gray.get_pixel(x, y)[0] as f32;
        Luma([((value - low) / (high - low) * 255.0) as u8])
    })
}

fn equalize_locally(gray: &GrayImage) -> GrayImage {
    let (width, height) = gray.dimensions();
    let across = TILES.min(width);
    let down = (across * height).div_ceil(width);
    let curves: Vec<[f32; 256]> = (0..across * down)
        .map(|tile| {
            let (tile_x, tile_y) = (tile % across, tile / across);
            let (left, top) = (tile_x * width / across, tile_y * height / down);
            let right = (tile_x + 1) * width / across;
            let bottom = (tile_y + 1) * height / down;
            tone_curve(&imageops::crop_imm(gray, left, top, right - left, bottom - top).to_image())
        })
        .collect();

    let position = |pixel: u32, size: u32, tiles: u32| {
        ((pixel as f32 + 0.5) * tiles as f32 / size as f32 - 0.5).clamp(0.0, (tiles - 1) as f32)
    };
    let mix = |from: f32, to: f32, amount: f32| from + (to - from) * amount;

    GrayImage::from_fn(width, height, |x, y| {
        let value = gray.get_pixel(x, y)[0];
        let (tile_x, tile_y) = (position(x, width, across), position(y, height, down));
        let curve = |tile_x: f32, tile_y: f32| {
            curves[(tile_y as u32 * across + tile_x as u32) as usize][value as usize]
        };
        let row = |tile_y: f32| {
            let (left, right) = (curve(tile_x, tile_y), curve(tile_x.ceil(), tile_y));
            mix(left, right, tile_x.fract())
        };
        let local = mix(row(tile_y), row(tile_y.ceil()), tile_y.fract());
        Luma([((local + value as f32) / 2.0) as u8])
    })
}

fn tone_curve(tile: &GrayImage) -> [f32; 256] {
    let mut histogram = [0.0; 256];
    for Luma([value]) in tile.pixels() {
        histogram[*value as usize] += 1.0;
    }
    let pixels = tile.len() as f32;
    let limit = CLIP_LIMIT * pixels / 256.0;
    let excess: f32 = histogram.iter().map(|count| (count - limit).max(0.0)).sum();

    let mut total = 0.0;
    histogram.map(|count: f32| {
        total += count.min(limit) + excess / 256.0;
        total / pixels * 255.0
    })
}

fn closest_glyph(toned: &GrayImage, col: u32, row: u32) -> char {
    let cell: [i32; 8] = std::array::from_fn(|i| {
        let i = i as u32;
        toned.get_pixel(col * 2 + i % 2, row * 4 + i / 2)[0].into()
    });
    let distance =
        |shape: &[i32; 8]| -> i32 { shape.iter().zip(&cell).map(|(a, b)| (a - b).pow(2)).sum() };
    GLYPHS
        .iter()
        .min_by_key(|(_, shape)| distance(shape))
        .map_or(' ', |(glyph, _)| *glyph)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    const EXIF_ROTATED_90: &[u8] = b"\xff\xe1\x00\x22Exif\0\0MM\x00\x2a\x00\x00\x00\x08\
        \x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00";

    #[test]
    fn keeps_proportions_with_characters_twice_as_tall_as_wide() {
        let art = draw(&DynamicImage::new_luma8(400, 200), 40);

        assert_eq!(art.lines().count(), 10);
        assert!(art.lines().all(|line| line.len() == 40));
    }

    #[test]
    fn leaves_black_empty_and_fills_white() {
        let black = draw(&DynamicImage::new_luma8(64, 64), 16);
        let white = GrayImage::from_pixel(64, 64, Luma([255]));
        let white = draw(&DynamicImage::ImageLuma8(white), 16);

        assert!(black.lines().all(|line| line.trim().is_empty()));
        assert!(!white.contains(' '));
    }

    #[test]
    fn picks_characters_by_shape_and_not_only_by_brightness() {
        let stripes = |start: u32| {
            let image = GrayImage::from_fn(200, 400, |_, y| {
                Luma([if (start..start + 10).contains(&(y % 40)) {
                    255
                } else {
                    0
                }])
            });
            draw(&DynamicImage::ImageLuma8(image), 10)
        };

        assert_eq!(stripes(0).trim_matches(['"', '\n']), "");
        assert_eq!(stripes(30).trim_matches(['_', '\n']), "");
    }

    #[test]
    fn shows_dark_drawing_on_transparent_background() {
        let logo = RgbaImage::from_fn(64, 64, |x, _| Rgba([0, 0, 0, if x < 32 { 255 } else { 0 }]));
        let art = draw(&DynamicImage::ImageRgba8(logo), 16);

        assert!(art
            .lines()
            .all(|line| line.starts_with(' ') && !line.ends_with(' ')));
    }

    #[test]
    fn survives_images_smaller_than_the_tile_grid() {
        assert_eq!(draw(&DynamicImage::new_luma8(1, 1), 1), " ");
        assert_eq!(
            draw(&DynamicImage::new_luma8(1, 60000), 1).lines().count(),
            2000
        );
    }

    #[tokio::test]
    async fn turns_phone_photos_upright() {
        let mut jpeg = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(400, 200)
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .unwrap();
        let mut photo = jpeg.into_inner();
        photo.splice(2..2, EXIF_ROTATED_90.iter().copied());
        let photo = ImageData::new("photo.jpg".into(), "image/jpeg".into(), photo, 400, 200);

        let art = AsciiConversionService::new()
            .convert_to_ascii(&photo, &ConversionConfig::new(40))
            .await
            .unwrap();

        assert_eq!(art.lines().count(), 40);
    }
}
