use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use laravel::config::Section;
use laravel::container::singleton;
use tract_onnx::prelude::*;

use super::perspective::{Bounds, Quad};

const INPUT_SIZE: u32 = 608;
const MAX_SIDE: u32 = 12_000;
const JPEG_QUALITY: u8 = 90;

type Model = TypedRunnableModel<TypedModel>;

#[derive(Clone, Section)]
pub struct PlateConfig {
    #[env("PLATE_CONFIDENCE", default = 0.25)]
    pub confidence: f32,
}

/// Finds license plates with an embedded YOLO model and covers each one with the badge image.
pub struct PlateMasker {
    model: Model,
    badge: RgbImage,
    confidence: f32,
}

pub struct MaskedPhoto {
    pub jpeg: Vec<u8>,
    pub plates: usize,
}

/// Where `model:download` puts the model.
pub fn model_path() -> PathBuf {
    laravel::config().app.resource_path("models/license-plate.onnx")
}

#[singleton]
async fn plate_masker(config: Section<PlateConfig>) -> laravel::Result<PlateMasker> {
    let model = model_path();

    if !model.exists() {
        laravel::abort!(
            503,
            "The model is missing. Run `cargo run --release -- model:download` first."
        );
    }

    let confidence = config.confidence;
    let badge: PathBuf = laravel::config().app.resource_path("images/plate-badge.png");

    let masker = laravel::task::spawn_blocking(move || PlateMasker::load(&model, &badge, confidence)).await??;

    Ok(masker)
}

impl PlateMasker {
    fn load(model: &Path, badge: &Path, confidence: f32) -> TractResult<Self> {
        let size = INPUT_SIZE as usize;
        let model = tract_onnx::onnx()
            .model_for_path(model)?
            .with_input_fact(0, f32::fact([1, 3, size, size]).into())?
            .into_optimized()?
            .into_runnable()?;
        let badge = image::open(badge)?.to_rgb8();

        Ok(Self {
            model,
            badge,
            confidence,
        })
    }

    /// Cover every plate in the photo. This is CPU-bound, so call it from a blocking task.
    pub fn mask(&self, photo: &DynamicImage) -> TractResult<MaskedPhoto> {
        let mut photo = photo.to_rgb8();
        let plates = self.detect(&photo)?;

        for plate in &plates {
            Quad::find(&photo, *plate).paint(&mut photo, &self.badge);
        }

        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY).encode_image(&photo)?;

        Ok(MaskedPhoto {
            jpeg,
            plates: plates.len(),
        })
    }

    fn detect(&self, photo: &RgbImage) -> TractResult<Vec<Bounds>> {
        let (width, height) = photo.dimensions();
        let scale = (INPUT_SIZE as f32 / width as f32).min(INPUT_SIZE as f32 / height as f32);
        let scaled_width = ((width as f32 * scale).round() as u32).max(1);
        let scaled_height = ((height as f32 * scale).round() as u32).max(1);
        let left = (INPUT_SIZE - scaled_width) / 2;
        let top = (INPUT_SIZE - scaled_height) / 2;

        // YOLO expects a square input, with the photo centered on gray.
        let mut canvas = RgbImage::from_pixel(INPUT_SIZE, INPUT_SIZE, Rgb([114; 3]));
        let scaled = imageops::resize(photo, scaled_width, scaled_height, FilterType::Triangle);
        imageops::replace(&mut canvas, &scaled, left.into(), top.into());

        let size = INPUT_SIZE as usize;
        let input = tract_ndarray::Array4::from_shape_fn((1, 3, size, size), |(_, channel, y, x)| {
            f32::from(canvas.get_pixel(x as u32, y as u32)[channel]) / 255.0
        });
        let output = self.model.run(tvec!(input.into_tensor().into()))?;

        // Each row is [batch, x1, y1, x2, y2, class, score].
        let rows = output[0]
            .to_array_view::<f32>()?
            .into_dimensionality::<tract_ndarray::Ix2>()?;

        Ok(rows
            .outer_iter()
            .filter(|row| row[6] >= self.confidence)
            .map(|row| Bounds {
                x1: (row[1] - left as f32) / scale,
                y1: (row[2] - top as f32) / scale,
                x2: (row[3] - left as f32) / scale,
                y2: (row[4] - top as f32) / scale,
            })
            .collect())
    }
}

/// Decode an uploaded photo, turned upright the way phones record it in EXIF.
pub fn decode(bytes: &[u8]) -> image::ImageResult<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);

    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(limits);

    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut photo = DynamicImage::from_decoder(decoder)?;
    photo.apply_orientation(orientation);

    Ok(photo)
}
