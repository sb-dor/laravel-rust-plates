use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;

use crate::services::plates::{self, PlateMasker};

/// Shown on the upload page. Keep it in step with the `max_kilobytes` rule below.
const MAX_KILOBYTES: u64 = 15360;

#[laravel::input]
#[validate(anyone)]
pub struct MaskPlates {
    #[validate(required, mimes("jpg", "png", "webp"), max_kilobytes(15360))]
    photo: UploadedFile,
}

pub async fn create() -> Page {
    inertia::render("Plates/Create", props! { maxKilobytes => MAX_KILOBYTES })
}

pub async fn store(masker: Inject<PlateMasker>, Valid(form): Valid<MaskPlates>) -> laravel::Result<Response> {
    let bytes = form.photo.bytes().await?;

    let Ok(photo) = task::spawn_blocking(move || plates::decode(&bytes)).await? else {
        laravel::abort!(422, "The photo could not be read.");
    };

    let masked = task::spawn_blocking(move || masker.mask(&photo)).await??;

    Ok(masked
        .jpeg
        .into_response()
        .with_header("content-type", "image/jpeg")
        .with_header("x-plates-found", masked.plates.to_string()))
}
