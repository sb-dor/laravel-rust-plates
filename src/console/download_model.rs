use laravel::console::{Console, command};
use laravel::http::client;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use sha2::{Digest, Sha256};
use tokio::fs::{self, File};
use tokio::io::AsyncWriteExt;

use crate::services::plates;

const URL: &str =
    "https://github.com/ankandrew/open-image-models/releases/download/assets/yolo-v9-s-608-license-plates-end2end.onnx";
const SHA256: &str = "2b878b38d9aa07b6ddc3ea75c4ffcb39869bc5c218e0a14002f60ab2f7b0be9a";

/// Download the license plate model.
#[command("model:download")]
async fn download_model(
    /// Download the model again, even if it's already here.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let path = plates::model_path();

    if path.exists() && !force {
        console.info("The model is already downloaded.");

        return Ok(0);
    }

    console.info("Downloading the model (27 MB)...");

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).await?;
    }

    // An interrupted download never looks like a finished one, because the model only gets its name at the end.
    let partial = path.with_extension("part");
    let mut file = File::create(&partial).await?;
    let mut hasher = Sha256::new();
    let mut chunks = client::get(URL)
        .timeout(10.minutes())
        .ensure_successful()
        .stream()
        .await?
        .chunks();

    while let Some(chunk) = chunks.try_next().await? {
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
    }

    file.flush().await?;
    drop(file);

    let checksum: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();

    if checksum != SHA256 {
        fs::remove_file(&partial).await?;
        console.error("The downloaded file doesn't match the expected checksum, so it was deleted. Please try again.");

        return Ok(1);
    }

    fs::rename(&partial, &path).await?;
    console.success("Model downloaded.");

    Ok(0)
}
