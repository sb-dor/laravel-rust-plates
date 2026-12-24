# laravel-rust-plates

Finds license plates in car photos and covers them with a badge at the same angle. Built with [Laravel for Rust](https://laravel.com/rust), with the YOLO model running right inside the app.

<p align="center">
  <img src="docs/kia.jpg" width="32%" alt="Kia seen from the rear right, plate covered">
  <img src="docs/passat.jpg" width="32%" alt="Volkswagen with a steeply angled plate, covered">
  <img src="docs/skoda.jpg" width="32%" alt="Škoda seen from the rear left, plate covered">
</p>

## Getting started

You need [Rust](https://rustup.rs) 1.99+ and [Node.js](https://nodejs.org) 22.18+ or 24.11+.

```shell
cp .env.example .env
npm install && npm run build
cargo run --release -- key:generate
cargo run --release -- model:download
cargo run --release -- migrate
cargo run --release
```

Open http://127.0.0.1:8000/plates and choose a photo ([screenshot](docs/screenshot.png)).

## Model

The YOLO model (27 MB) is not stored in the repository. This command downloads it from [open-image-models](https://github.com/ankandrew/open-image-models), verifies its checksum, and saves it to `resources/models/license-plate.onnx`:

```shell
cargo run --release -- model:download
```

You only need to run it once. Add `--force` to download the model again. Until the model is there, the app starts but answers photo uploads with a `503`.

## API

```shell
curl -F photo=@car.jpg http://127.0.0.1:8000/api/mask-plate -o masked.jpg
```

Accepts JPG, PNG, or WebP up to 15 MB and returns a JPEG. The `X-Plates-Found` header holds the number of plates covered.

> [!IMPORTANT]
> If it is `0`, the photo came back **unmasked**.

## Configuration

- Badge image: `resources/images/plate-badge.png`
- Detection sensitivity: `PLATE_CONFIDENCE` in `.env`
- Plate detection and perspective: `src/services/`

## License

The code is under the [MIT license](LICENSE.md). The model and some of the photos come from [open-image-models](https://github.com/ankandrew/open-image-models) and [fast-alpr](https://github.com/ankandrew/fast-alpr). The model weights have no separate license stated, so check with the author before commercial use.
