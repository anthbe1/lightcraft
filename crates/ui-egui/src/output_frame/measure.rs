//! Size the guide in the cropped output coordinate system. The source map includes straightening,
//! flips, lens corrections and perspective. Only a moving warp needs a sampling estimate.

use lightcraft_geom::{Point, Rect, Vec2};
use lightcraft_pipeline::geometry::Frame;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Coverage {
    Native,
    Estimated,
    TooSmall,
    OutsideSource,
    Uncertain,
}

impl Coverage {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Native => "Smallest crop without enlargement",
            Self::Estimated => "Estimated minimum after correction",
            Self::TooSmall => "Enlargement required",
            Self::OutsideSource => "Frame extends outside the original",
            Self::Uncertain => "Source coverage uncertain",
        }
    }
}

#[derive(Clone, Copy, Serialize)]
pub(super) struct Guide {
    pub rect: Rect,
    pub coverage: Coverage,
}

/// The smallest number of source pixels per output pixel in any direction (the smaller
/// singular value of the local two-dimensional map). Area alone can hide a stretched axis.
fn least_scale(dx: Vec2, dy: Vec2) -> f64 {
    let largest = ((dx.x + dy.y).hypot(dx.y - dy.x) + (dx.x - dy.y).hypot(dx.y + dy.x)) * 0.5;
    if largest > 0.0 { dx.cross(dy).abs() / largest } else { 0.0 }
}

pub(super) fn measure(frame: &Frame, target: [u32; 2], center: [f64; 2]) -> Guide {
    let (w, h) = frame.native_size();
    let (tw, th) = (f64::from(target[0]), f64::from(target[1]));
    let limit = (w / tw).min(h / th);
    let mut scale = limit.min(1.0);
    let to_oriented = frame.out_to_oriented(1, 1);
    let warp = frame.warp.as_ref().filter(|wp| wp.moves_pixels());
    let in_source = |p: Point| (-1e-6..=frame.ow + 1e-6).contains(&p.x) && (-1e-6..=frame.oh + 1e-6).contains(&p.y);
    // A crop can be narrower than a pixel, or empty after reading a sidecar.
    if !(limit.is_finite() && limit > 0.0) {
        return Guide { rect: Rect::UNIT, coverage: Coverage::TooSmall };
    }
    let mut refinements = 0;
    loop {
        let (rw, rh) = ((tw * scale / w).min(1.0), (th * scale / h).min(1.0));
        let center = Point::new(center[0].clamp(rw / 2.0, 1.0 - rw / 2.0), center[1].clamp(rh / 2.0, 1.0 - rh / 2.0));
        let rect = Rect::from_center(center, rw, rh);
        let Some(wp) = warp else {
            let inside =
                [rect.x0, rect.x1].into_iter().all(|x| [rect.y0, rect.y1].into_iter().all(|y| in_source(to_oriented.apply(Point::new(x, y)))));
            let coverage = if !inside {
                Coverage::OutsideSource
            } else if limit < 1.0 {
                Coverage::TooSmall
            } else {
                Coverage::Native
            };
            return Guide { rect, coverage };
        };
        // Sample the edges as well as the interior. A full-size export can contain locally
        // enlarged pixels, even when the corrected image has the same dimensions as the file.
        let mut least = scale;
        let channels: &[usize] = if wp.per_channel() { &[0, 1, 2] } else { &[1] };
        let dx = to_oriented.apply(Point::new(rw / tw, 0.0)) - to_oriented.apply(Point::ZERO);
        let dy = to_oriented.apply(Point::new(0.0, rh / th)) - to_oriented.apply(Point::ZERO);
        for i in 0..=6 {
            for j in 0..=6 {
                let p = to_oriented.apply(Point::new(rect.x0 + rw * f64::from(i) / 6.0, rect.y0 + rh * f64::from(j) / 6.0));
                for &ch in channels {
                    let q = wp.to_source(p, ch);
                    if !in_source(q) {
                        return Guide { rect, coverage: Coverage::OutsideSource };
                    }
                    least = least.min(least_scale(wp.to_source(p + dx, ch) - q, wp.to_source(p + dy, ch) - q));
                }
            }
        }
        if least >= 1.0 - 1e-8 {
            return Guide { rect, coverage: Coverage::Estimated };
        }
        if scale >= limit {
            return Guide { rect, coverage: Coverage::TooSmall };
        }
        if refinements == 7 {
            return Guide { rect, coverage: Coverage::Uncertain };
        }
        scale = (scale / least * 1.00001).min(limit);
        refinements += 1;
    }
}
