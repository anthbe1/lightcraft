//! EOS R10 and EOS R8 Mark II CR3 focus frames. See docs/focus-points.md for the tag sources and corpus evidence.

use std::io;

use craft_tiff::{Tiff, Value, tags};
use lightcraft_geom::Point;

use super::{FocusPoint, MAX_HEADER_BYTES};
use crate::{Orientation, Rect, cr3};

const MODELS: [&str; 2] = ["Canon EOS R10", "Canon EOS R8 Mark II"];
const AF_INFO: u16 = 0x0026;
const CAMERA_SETTINGS: u16 = 0x0001;
const ASPECT_INFO: u16 = 0x009a;
const CR3_PREFIX: usize = 64 * 1024;

pub(super) fn camera_supported(camera: &str) -> bool {
    let camera = camera.trim();
    MODELS.iter().any(|m| camera.eq_ignore_ascii_case(m) || camera.strip_prefix("Canon ").is_some_and(|c| c.eq_ignore_ascii_case(m)))
}

pub(crate) fn extract(bytes: &[u8]) -> Option<FocusPoint> {
    let prefix = &bytes[..bytes.len().min(CR3_PREFIX)];
    parts(prefix)
        .or_else(|| {
            let extended = &bytes[..bytes.len().min(MAX_HEADER_BYTES as usize)];
            (extended.len() > prefix.len()).then(|| parts(extended)).flatten()
        })
        .and_then(read)
}

pub(super) fn read_header(len: u64, mut prefix: Vec<u8>, read_at: &mut dyn FnMut(u64, &mut [u8]) -> io::Result<()>) -> io::Result<super::HeaderRead> {
    extend(&mut prefix, len.min(CR3_PREFIX as u64), read_at)?;
    let mut found = parts(&prefix);
    if found.is_none() && (prefix.len() as u64) < len {
        extend(&mut prefix, len.min(MAX_HEADER_BYTES), read_at)?;
        found = parts(&prefix);
    }
    Ok(super::HeaderRead { focus: found.and_then(read), bytes_read: prefix.len() as u64 })
}

fn extend(bytes: &mut Vec<u8>, end: u64, read_at: &mut dyn FnMut(u64, &mut [u8]) -> io::Result<()>) -> io::Result<()> {
    let start = bytes.len();
    bytes.resize(end as usize, 0);
    if start < bytes.len() {
        read_at(start as u64, &mut bytes[start..])?;
    }
    Ok(())
}

fn parts(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let file = cr3::parse_cr3(bytes)?;
    Some((file.cmt[0]?, file.cmt[2]?))
}

fn read((identity, maker): (&[u8], &[u8])) -> Option<FocusPoint> {
    let identity = Tiff::parse(identity).ok()?;
    let ifd = identity.ifds.first()?;
    if ifd.string(tags::MAKE)?.trim() != "Canon" || !MODELS.contains(&ifd.string(tags::MODEL)?.trim()) {
        return None;
    }
    let orientation = Orientation::from_exif(ifd.u16(tags::ORIENTATION).unwrap_or(1));
    let maker = Tiff::parse(maker).ok()?;
    let maker = maker.ifds.first()?;
    let Value::Short(words) = maker.value(AF_INFO)? else { return None };
    let [size, area, count, valid, image_w, image_h, w, h, data @ ..] = words.as_slice() else { return None };
    if *area == 0 || *valid == 0 || valid > count || usize::from(*size) != words.len() * 2 {
        return None;
    }
    let Value::Long(aspect) = maker.value(ASPECT_INFO)? else { return None };
    // The full 3:2 image area is the only mapping verified at the AF grid's scale.
    if [w, h] != [image_w, image_h] || *w == 0 || *h == 0 || aspect.as_slice() != [0, u32::from(*w), u32::from(*h), 0, 0] {
        return None;
    }
    let mode = maker.value(CAMERA_SETTINGS).and_then(|settings| settings.get_u64(7));
    if matches!(mode, Some(3 | 6)) {
        return None;
    }
    let n = usize::from(*count);
    let (geometry, masks) = data.split_at_checked(4 * n)?;
    let in_focus = masks.get(..n.div_ceil(16))?;
    let (w, h) = (f64::from(*w), f64::from(*h));
    let mut frames: Vec<_> = (0..usize::from(*valid))
        .filter(|i| in_focus[i / 16] & (1 << (i % 16)) != 0)
        .filter_map(|i| {
            let bw = f64::from(geometry[i]);
            let bh = f64::from(geometry[n + i]);
            let x = 0.5 + f64::from(geometry[2 * n + i] as i16) / w;
            let y = 0.5 - f64::from(geometry[3 * n + i] as i16) / h;
            (bw > 0.0 && bh > 0.0 && bw <= w && bh <= h && (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
                .then(|| Rect::from_center(Point { x, y }, bw / w, bh / h))
        })
        .collect();
    let rect = frames.iter().copied().reduce(|a, b| a.union(&b))?;
    for frame in &mut frames {
        *frame = orientation.map_norm_rect(*frame);
    }
    FocusPoint {
        rect: orientation.map_norm_rect(rect),
        frames,
        mode: match mode {
            Some(0 | 256) => Some("One-shot AF"),
            Some(1 | 257) => Some("Servo AF"),
            Some(2 | 258) => Some("AI Focus AF"),
            _ => None,
        }
        .map(str::to_owned),
        area: match area {
            9 => Some("Spot AF"),
            13 => Some("1-point AF"),
            19 => Some("Flexible Zone AF 1"),
            20 => Some("Flexible Zone AF 2"),
            21 => Some("Flexible Zone AF 3"),
            22 => Some("Whole Area AF"),
            _ => None,
        }
        .map(str::to_owned),
        tracking: None,
    }
    .sanitized()
}
