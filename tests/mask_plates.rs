use laravel::http::client::Attachment;
use laravel::testing::prelude::*;

#[laravel::test]
async fn it_covers_every_plate_in_a_photo(app: Application) {
    app.post("/api/mask-plate")
        .attach("photo", Attachment::from_path("tests/fixtures/car.png"))
        .await
        .assert_ok()
        .assert_header("content-type", "image/jpeg")
        .assert_header("x-plates-found", "2");
}

#[laravel::test]
async fn it_returns_a_photo_without_plates(app: Application) {
    app.post("/api/mask-plate")
        .attach("photo", Attachment::fake_image("empty.png", 640, 480))
        .await
        .assert_ok()
        .assert_header("x-plates-found", "0");
}

#[laravel::test]
async fn it_rejects_files_that_are_not_photos(app: Application) {
    app.post("/api/mask-plate")
        .attach("photo", Attachment::fake("report.pdf", 10))
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
}

#[laravel::test]
async fn the_upload_page_renders(app: Application) {
    app.get("/plates")
        .await
        .assert_inertia()
        .component("Plates/Create")
        .has("maxKilobytes");
}
