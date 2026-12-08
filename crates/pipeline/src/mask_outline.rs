//! Trace the half-coverage boundary of the evaluated mask once per render.
//! Coordinates are fractions of the rendered frame, so a display resize keeps the outline aligned.

use lightcraft_raster::Plane;

/// Closed paths, including holes. Each path repeats its first point at the end.
pub type MaskOutline = Vec<Vec<[f32; 2]>>;

pub(crate) fn trace(alpha: &Plane) -> MaskOutline {
    let (w, h) = (alpha.width, alpha.height);
    let stride = w + 1;
    // Outgoing grid edges at each pixel corner. Travel with the selected pixel on the right.
    let mut edges = vec![0u8; stride * (h + 1)];
    let inside = |x: usize, y: usize| alpha.data[y * w + x] >= 0.5;
    for y in 0..h {
        for x in 0..w {
            if !inside(x, y) {
                continue;
            }
            let i = y * stride + x;
            if y == 0 || !inside(x, y - 1) {
                edges[i] |= 1; // east
            }
            if x + 1 == w || !inside(x + 1, y) {
                edges[i + 1] |= 2; // south
            }
            if y + 1 == h || !inside(x, y + 1) {
                edges[i + stride + 1] |= 4; // west
            }
            if x == 0 || !inside(x - 1, y) {
                edges[i + stride] |= 8; // north
            }
        }
    }

    let point = |i: usize| [(i % stride) as f32 / w as f32, (i / stride) as f32 / h as f32];
    let mut paths = Vec::new();
    for start in 0..edges.len() {
        while edges[start] != 0 {
            let mut path = vec![point(start)];
            let mut at = start;
            let mut direction = edges[at].trailing_zeros();
            loop {
                edges[at] &= !(1 << direction);
                at = match direction {
                    0 => at + 1,
                    1 => at + stride,
                    2 => at - 1,
                    _ => at - stride,
                };
                if at == start {
                    path.push(point(start));
                    break;
                }
                // At a diagonal contact, turn right to keep the two islands separate.
                let right = (direction + 1) % 4;
                let next = if edges[at] & (1 << right) != 0 { right } else { edges[at].trailing_zeros() };
                if direction != next {
                    path.push(point(at));
                }
                direction = next;
            }
            paths.push(path);
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_separates_touching_islands_and_traces_a_subtracted_hole() {
        let mut alpha = Plane::new(7, 7);
        for y in 1..5 {
            for x in 0..5 {
                alpha.data[y * 7 + x] = 0.51;
            }
        }
        alpha.data[2 * 7 + 2] = 0.49;
        alpha.data[5 * 7 + 5] = 1.0;
        let paths = trace(&alpha);
        assert_eq!(paths.len(), 3, "outer edge, hole and diagonally touching island");
        assert!(paths.iter().all(|p| p.first() == p.last()));
        let area = |p: &Vec<[f32; 2]>| p.windows(2).map(|ab| ab[0][0] * ab[1][1] - ab[0][1] * ab[1][0]).sum::<f32>();
        assert_eq!(paths.iter().filter(|p| area(p) < 0.0).count(), 1, "only the hole winds the other way");
        assert!(paths.iter().flatten().any(|p| p[0] == 0.0), "a selection can meet the frame");
        alpha.data.fill(0.49);
        assert!(trace(&alpha).is_empty());
    }
}
