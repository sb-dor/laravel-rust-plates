use std::ops::{Range, RangeInclusive};

use image::imageops::{self, FilterType};
use image::{GrayImage, Rgb, RgbImage};

/// Width the plate is scaled to before its slopes are measured.
const ANALYSIS_WIDTH: u32 = 240;
const SLOPE_STEP: f32 = 0.01;
const MAX_SHEAR: f32 = 0.6;

/// How much the slopes of the top and bottom edges may differ from the plate's overall slope.
const MAX_CONVERGENCE: f32 = 0.08;

/// How far the badge reaches past the detected plate, as a share of the plate's width and height.
const MARGIN_X: f32 = 0.03;
const MARGIN_Y: f32 = 0.05;

/// Slopes are only trusted when they align edges this much better than a typical slope does.
const MIN_CONTRAST: f32 = 1.25;

/// Samples per pixel along each axis, which smooths the badge and its outline.
const SAMPLES: u32 = 3;

/// The narrowest shape the badge is squeezed into. Squarer plates get black bars instead.
const MIN_ASPECT: f32 = 1.6;

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// A plate's corners, clockwise from the top left.
#[derive(Clone, Copy, Debug)]
pub struct Quad(pub [Point; 4]);

impl Quad {
    /// Work out how the plate inside `bounds` is turned.
    ///
    /// The plate's frame and text have edges parallel to its sides, so the slopes that line those edges up are the
    /// slopes of its sides. A tight bounding box then leaves only one place for each corner.
    pub fn find(photo: &RgbImage, bounds: Bounds) -> Self {
        let (width, height) = (bounds.x2 - bounds.x1, bounds.y2 - bounds.y1);
        let padded = Bounds {
            x1: bounds.x1 - width * MARGIN_X,
            y1: bounds.y1 - height * MARGIN_Y,
            x2: bounds.x2 + width * MARGIN_X,
            y2: bounds.y2 + height * MARGIN_Y,
        };
        let (x, y) = (bounds.x1.max(0.0) as u32, bounds.y1.max(0.0) as u32);
        let crop_width = (width as u32).min(photo.width().saturating_sub(x));
        let crop_height = (height as u32).min(photo.height().saturating_sub(y));

        if crop_width < 24 || crop_height < 8 {
            return Self::inscribed(padded, 0.0, 0.0, 0.0);
        }

        let crop = imageops::crop_imm(photo, x, y, crop_width, crop_height).to_image();
        let scaled_height = (ANALYSIS_WIDTH * crop_height / crop_width).max(8);
        let gray = imageops::resize(
            &imageops::grayscale(&crop),
            ANALYSIS_WIDTH,
            scaled_height,
            FilterType::Triangle,
        );

        // The background can have stronger lines than one side of the plate, so each side must stay near the slope of
        // the plate as a whole.
        let max_slope = 0.7 * height / width;
        let middle = scaled_height / 2;
        let whole = edge_slope(&gray, Axis::Horizontal, 1..scaled_height - 1, -max_slope..=max_slope).unwrap_or(0.0);
        let near = (whole - MAX_CONVERGENCE).max(-max_slope)..=(whole + MAX_CONVERGENCE).min(max_slope);
        let top = edge_slope(&gray, Axis::Horizontal, 1..middle, near.clone()).unwrap_or(whole);
        let bottom = edge_slope(&gray, Axis::Horizontal, middle..scaled_height - 1, near).unwrap_or(whole);
        let shear = edge_slope(&gray, Axis::Vertical, 1..scaled_height - 1, -MAX_SHEAR..=MAX_SHEAR).unwrap_or(0.0);

        Self::inscribed(padded, top, bottom, shear)
    }

    /// The quad with these slopes that touches all four sides of `bounds`.
    fn inscribed(bounds: Bounds, top: f32, bottom: f32, shear: f32) -> Self {
        let Bounds { x1, y1, x2, y2 } = bounds;
        let top_line = |x: f32| y1 + if top >= 0.0 { top * (x - x1) } else { top * (x - x2) };
        let bottom_line = |x: f32| {
            y2 + if bottom >= 0.0 {
                bottom * (x - x2)
            } else {
                bottom * (x - x1)
            }
        };

        // Each side passes through whichever of its corners sticks out the furthest.
        let left_anchor = if shear >= 0.0 { top_line(x1) } else { bottom_line(x1) };
        let right_anchor = if shear >= 0.0 { bottom_line(x2) } else { top_line(x2) };
        let left_line = |y: f32| x1 + shear * (y - left_anchor);
        let right_line = |y: f32| x2 + shear * (y - right_anchor);

        let corner = |side: &dyn Fn(f32) -> f32, edge: &dyn Fn(f32) -> f32, start: f32| {
            let mut x = start;
            for _ in 0..8 {
                x = side(edge(x));
            }
            (x, edge(x))
        };

        Self([
            corner(&left_line, &top_line, x1),
            corner(&right_line, &top_line, x2),
            corner(&right_line, &bottom_line, x2),
            corner(&left_line, &bottom_line, x1),
        ])
    }

    /// Draw the badge onto the photo in the plate's perspective.
    pub fn paint(&self, photo: &mut RgbImage, badge: &RgbImage) {
        let Some(to_badge) = Homography::onto(self.0).inverse() else {
            return;
        };

        let [top_left, top_right, bottom_right, bottom_left] = self.0;
        let width = distance(top_left, top_right).max(distance(bottom_left, bottom_right));
        let height = distance(top_left, bottom_left).max(distance(top_right, bottom_right));
        let badge = fit(badge, width, height);

        let xs = self.0.map(|point| point.0);
        let ys = self.0.map(|point| point.1);
        let first = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min).floor().max(0.0) as u32;
        let last = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max).ceil().max(0.0) as u32;

        for y in first(ys)..last(ys).min(photo.height()) {
            for x in first(xs)..last(xs).min(photo.width()) {
                let original = *photo.get_pixel(x, y);
                let mut sum = [0.0; 3];

                for sample in 0..SAMPLES * SAMPLES {
                    let offset = |index: u32| (index as f32 + 0.5) / SAMPLES as f32;
                    let point = (x as f32 + offset(sample % SAMPLES), y as f32 + offset(sample / SAMPLES));
                    let (u, v) = to_badge.apply(point);
                    let color = if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        imageops::sample_bilinear(&badge, u, v).unwrap_or(Rgb([0; 3]))
                    } else {
                        original
                    };

                    for (total, channel) in sum.iter_mut().zip(color.0) {
                        *total += f32::from(channel);
                    }
                }

                let samples = (SAMPLES * SAMPLES) as f32;
                photo.put_pixel(x, y, Rgb(sum.map(|total| (total / samples).round() as u8)));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

/// The slope that best lines up the edges running along `axis` within `rows`, or `None` when no slope stands out.
fn edge_slope(gray: &GrayImage, axis: Axis, rows: Range<u32>, slopes: RangeInclusive<f32>) -> Option<f32> {
    let brightness = |x: u32, y: u32| f32::from(gray.get_pixel(x, y)[0]);
    let mut edges = Vec::new();

    for y in rows {
        for x in 1..gray.width() - 1 {
            let (across, along, gradient) = match axis {
                Axis::Horizontal => (y as f32, x as f32, brightness(x, y + 1) - brightness(x, y - 1)),
                Axis::Vertical => (x as f32, y as f32, brightness(x + 1, y) - brightness(x - 1, y)),
            };
            edges.push((across, along, gradient));
        }
    }

    // Edges fall into the same few bins when the slope is right, which makes the sum of squares peak.
    let limit = slopes.start().abs().max(slopes.end().abs());
    let offset = limit * gray.width().max(gray.height()) as f32 + 1.0;
    let bins = (2.0 * offset) as usize + gray.width().max(gray.height()) as usize + 2;
    let first = (slopes.start() / SLOPE_STEP).ceil() as i32;
    let last = (slopes.end() / SLOPE_STEP).floor() as i32;
    let energies: Vec<(f32, f32)> = (first..=last)
        .map(|step| {
            let slope = step as f32 * SLOPE_STEP;
            let mut sums = vec![0.0_f32; bins];

            for (across, along, gradient) in &edges {
                let position = across - slope * along + offset;
                let bin = position as usize;
                let share = position - bin as f32;
                sums[bin] += gradient * (1.0 - share);
                sums[bin + 1] += gradient * share;
            }

            (slope, sums.iter().map(|sum| sum * sum).sum())
        })
        .collect();

    let mut sorted: Vec<f32> = energies.iter().map(|(_, energy)| *energy).collect();
    sorted.sort_by(f32::total_cmp);
    let typical = *sorted.get(sorted.len() / 2)?;

    energies
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, energy)| *energy > typical * MIN_CONTRAST)
        .map(|(slope, _)| slope)
}

/// Scale the badge to about the size it's drawn at, adding black bars for plates that are close to square.
fn fit(badge: &RgbImage, width: f32, height: f32) -> RgbImage {
    let canvas_width = (width.ceil() as u32 * 2).max(2);
    let canvas_height = (height.ceil() as u32 * 2).max(2);
    let badge_height = ((canvas_width as f32 / MIN_ASPECT) as u32).clamp(1, canvas_height);
    let scaled = imageops::resize(badge, canvas_width, badge_height, FilterType::Lanczos3);

    let mut canvas = RgbImage::new(canvas_width, canvas_height);
    imageops::replace(&mut canvas, &scaled, 0, ((canvas_height - badge_height) / 2).into());

    canvas
}

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A projective transform, stored row by row.
struct Homography([f32; 9]);

impl Homography {
    /// Map the unit square onto the given corners.
    fn onto([p0, p1, p2, p3]: [Point; 4]) -> Self {
        let (dx1, dy1) = (p1.0 - p2.0, p1.1 - p2.1);
        let (dx2, dy2) = (p3.0 - p2.0, p3.1 - p2.1);
        let (sx, sy) = (p0.0 - p1.0 + p2.0 - p3.0, p0.1 - p1.1 + p2.1 - p3.1);
        let determinant = dx1 * dy2 - dx2 * dy1;
        let g = (sx * dy2 - dx2 * sy) / determinant;
        let h = (dx1 * sy - sx * dy1) / determinant;

        Self([
            p1.0 - p0.0 + g * p1.0,
            p3.0 - p0.0 + h * p3.0,
            p0.0,
            p1.1 - p0.1 + g * p1.1,
            p3.1 - p0.1 + h * p3.1,
            p0.1,
            g,
            h,
            1.0,
        ])
    }

    /// The reverse transform. Its scale is arbitrary, which `apply` divides out.
    fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);

        (determinant.is_finite() && determinant.abs() > f32::EPSILON).then_some({
            Self([
                e * i - f * h,
                c * h - b * i,
                b * f - c * e,
                f * g - d * i,
                a * i - c * g,
                c * d - a * f,
                d * h - e * g,
                b * g - a * h,
                a * e - b * d,
            ])
        })
    }

    fn apply(&self, (x, y): Point) -> Point {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        let w = g * x + h * y + i;

        ((a * x + b * y + c) / w, (d * x + e * y + f) / w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_follows_the_angle_of_a_turned_plate() {
        let corners = [(66.0, 50.0), (260.0, 88.0), (250.0, 150.0), (56.0, 108.0)];
        let mut photo = RgbImage::from_pixel(320, 200, Rgb([190; 3]));
        Quad(corners).paint(&mut photo, &RgbImage::from_pixel(520, 112, Rgb([20; 3])));

        let bounds = Bounds {
            x1: 56.0,
            y1: 50.0,
            x2: 260.0,
            y2: 150.0,
        };
        let Quad(found) = Quad::find(&photo, bounds);

        for (found, expected) in found.into_iter().zip(corners) {
            assert!(
                distance(found, expected) < 14.0,
                "{found:?} is too far from {expected:?}"
            );
        }
    }

    #[test]
    fn it_covers_the_whole_box_when_the_angle_is_unclear() {
        let photo = RgbImage::from_pixel(320, 200, Rgb([128; 3]));
        let Quad([top_left, _, bottom_right, _]) = Quad::find(
            &photo,
            Bounds {
                x1: 50.0,
                y1: 50.0,
                x2: 250.0,
                y2: 100.0,
            },
        );

        assert!(top_left.0 < 50.0 && top_left.1 < 50.0);
        assert!(bottom_right.0 > 250.0 && bottom_right.1 > 100.0);
    }
}
