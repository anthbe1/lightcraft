use crate::{Orientation, Rect};
pub use craft_metadata::focus::{HEADER_PREFIX, MAX_HEADER_BYTES, synthetic_arw};

pub(crate) mod canon;

pub fn camera_supported(camera: &str) -> bool {
    canon::camera_supported(camera) || craft_metadata::focus::camera_supported(camera)
}

/// Whether an existing photo from this camera and file format should be scanned.
pub fn file_supported(camera: &str, extension: &str) -> bool {
    match extension {
        "cr3" => canon::camera_supported(camera),
        "arw" | "jpg" | "jpeg" => craft_metadata::focus::camera_supported(camera),
        _ => false,
    }
}

pub fn decoder_tag() -> String {
    format!("{};canon-eos-r10-r8m2-cr3-v3", craft_metadata::focus::decoder_tag())
}

pub struct HeaderRead {
    pub focus: Option<FocusPoint>,
    pub bytes_read: u64,
}

pub fn read_header(len: u64, read_at: &mut dyn FnMut(u64, &mut [u8]) -> std::io::Result<()>) -> std::io::Result<HeaderRead> {
    let mut prefix = vec![0; len.min(HEADER_PREFIX) as usize];
    if !prefix.is_empty() {
        read_at(0, &mut prefix)?;
    }
    if crate::cr3::is_cr3(&prefix) {
        return canon::read_header(len, prefix, read_at);
    }
    craft_metadata::focus::read_header(len, &mut |offset, buf| {
        // The shared reader starts with the same prefix.
        if offset == 0 && buf.len() == prefix.len() {
            buf.copy_from_slice(&prefix);
            Ok(())
        } else {
            read_at(offset, buf)
        }
    })
    .map(|r| HeaderRead { focus: r.focus.map(crate::convert::focus_from_craft), bytes_read: r.bytes_read })
}
use serde::{Deserialize, Serialize};

/// Where the camera focused, on the upright photo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusPoint {
    /// The enclosing focus box, in the photo's full, EXIF-oriented frame (y down, 0..1 on both axes).
    pub rect: Rect,
    /// Individual in-focus frames in the same coordinates, when the decoder can supply them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<Rect>,
    /// Focus mode as the camera names it (`AF-C`, `AF-S`, `DMF`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The AF area chosen on the camera (`Wide`, `Zone`, `Flexible Spot`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    /// What the camera followed, when it says (`Animal Eye Tracking`, `Face tracking`, `Lock On AF`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking: Option<String>,
}

impl FocusPoint {
    /// The box's centre (normalized, upright).
    pub fn center(&self) -> (f64, f64) {
        ((self.rect.x0 + self.rect.x1) / 2.0, (self.rect.y0 + self.rect.y1) / 2.0)
    }
    /// The words that describe it, in order (mode, area, tracking), for "AF-C · Wide · Animal Eye Tracking".
    pub fn words(&self) -> Vec<&str> {
        [&self.mode, &self.area, &self.tracking].into_iter().filter_map(|s| s.as_deref()).filter(|s| !s.is_empty()).collect()
    }
    /// The box clipped to the frame and checked: `None` when it is not a usable box.
    pub fn sanitized(self) -> Option<FocusPoint> {
        let craft_fp =
            craft_metadata::FocusPoint { rect: crate::convert::rect_to_craft(self.rect), mode: self.mode, area: self.area, tracking: self.tracking };
        let mut focus = crate::convert::focus_from_craft(craft_fp.sanitized()?);
        focus.frames = self.frames;
        focus.frames.retain_mut(|r| {
            if ![r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()) {
                return false;
            }
            *r = r.intersect(&Rect::UNIT);
            !r.is_empty()
        });
        Some(focus)
    }
    /// Orient a normalized sensor-frame box to the upright photo's frame.
    pub fn orient_box(r: Rect, o: Orientation) -> Rect {
        match o.to_exif() {
            2 => Rect { x0: 1.0 - r.x1, y0: r.y0, x1: 1.0 - r.x0, y1: r.y1 },
            3 => Rect { x0: 1.0 - r.x1, y0: 1.0 - r.y1, x1: 1.0 - r.x0, y1: 1.0 - r.y0 },
            4 => Rect { x0: r.x0, y0: 1.0 - r.y1, x1: r.x1, y1: 1.0 - r.y0 },
            5 => Rect { x0: r.y0, y0: r.x0, x1: r.y1, y1: r.x1 },
            6 => Rect { x0: 1.0 - r.y1, y0: r.x0, x1: 1.0 - r.y0, y1: r.x1 },
            7 => Rect { x0: 1.0 - r.y1, y0: 1.0 - r.x1, x1: 1.0 - r.y0, y1: 1.0 - r.x0 },
            8 => Rect { x0: r.y0, y0: 1.0 - r.x1, x1: r.y1, y1: 1.0 - r.x0 },
            _ => r,
        }
    }
}
