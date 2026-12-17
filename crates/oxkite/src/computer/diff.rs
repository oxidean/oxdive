//! Bounding-box frame diffing (`frame-diff` ADR): pixel-compare two raw
//! RGBA frames, emit the changed region as a [`FrameDiff`]. Coarser than
//! damage regions — acceptable at agent time-scales; XDamage/pipewire
//! damage is a documented future optimization.

use bytes::Bytes;
use oxkite_core::action::Rect;
use oxkite_core::computer::{Frame, FrameDiff, FrameFormat};

/// Compute the diff between `prev` and `next` raw-RGBA frames.
///
/// `None` when: dims/formats differ (caller should ship the full `next`
/// frame instead), no pixels changed, or `prev` is absent.
pub fn bbox_diff(prev: Option<&Frame>, next: &Frame) -> Option<FrameDiff> {
    let prev = prev?;
    if prev.format != FrameFormat::Rgba
        || next.format != FrameFormat::Rgba
        || prev.width != next.width
        || prev.height != next.height
        || prev.display_id != next.display_id
    {
        return None;
    }
    let (w, h) = (next.width as usize, next.height as usize);
    let (a, b) = (prev.data.as_ref(), next.data.as_ref());
    if a.len() != b.len() || a.len() != w * h * 4 {
        return None;
    }

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..h {
        let row = y * w * 4;
        for x in 0..w {
            let i = row + x * 4;
            if a[i..i + 4] != b[i..i + 4] {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x < min_x {
        return None; // identical
    }

    let (rw, rh) = (max_x - min_x + 1, max_y - min_y + 1);
    let mut payload = Vec::with_capacity(rw * rh * 4);
    for y in min_y..=max_y {
        let start = (y * w + min_x) * 4;
        payload.extend_from_slice(&b[start..start + rw * 4]);
    }
    Some(FrameDiff {
        display_id: next.display_id,
        regions: vec![Rect {
            x: min_x as i32,
            y: min_y as i32,
            w: rw as u32,
            h: rh as u32,
        }],
        data: Bytes::from(payload),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(d: u32, w: u32, h: u32, px: u8) -> Frame {
        Frame {
            display_id: d,
            width: w,
            height: h,
            format: FrameFormat::Rgba,
            data: Bytes::from(vec![px; (w * h * 4) as usize]),
        }
    }

    #[test]
    fn none_without_prev() {
        assert!(bbox_diff(None, &frame(0, 2, 2, 7)).is_none());
    }

    #[test]
    fn none_on_identical() {
        let f = frame(0, 4, 4, 9);
        assert!(bbox_diff(Some(&f), &f).is_none());
    }

    #[test]
    fn none_on_dim_mismatch() {
        let a = frame(0, 4, 4, 1);
        let b = frame(0, 8, 8, 1);
        assert!(bbox_diff(Some(&a), &b).is_none());
    }

    #[test]
    fn bbox_covers_single_changed_pixel() {
        let mut a = vec![0u8; 4 * 4 * 4];
        let mut b = a.clone();
        // flip pixel (2,1)
        b[(4 + 2) * 4] = 255;
        let fa = Frame {
            display_id: 0,
            width: 4,
            height: 4,
            format: FrameFormat::Rgba,
            data: Bytes::from(std::mem::take(&mut a)),
        };
        let mut fb = fa.clone();
        fb.data = Bytes::from(b);
        let d = bbox_diff(Some(&fa), &fb).unwrap();
        assert_eq!(
            d.regions,
            &[Rect {
                x: 2,
                y: 1,
                w: 1,
                h: 1
            }]
        );
        assert_eq!(d.data.len(), 4);
    }

    #[test]
    fn bbox_spans_scattered_changes() {
        let mut b = vec![0u8; 8 * 8 * 4];
        b[0] = 1; // (0,0)
        b[(7 * 8 + 7) * 4] = 1; // (7,7)
        let fa = Frame {
            display_id: 0,
            width: 8,
            height: 8,
            format: FrameFormat::Rgba,
            data: Bytes::from(vec![0u8; 8 * 8 * 4]),
        };
        let fb = Frame {
            data: Bytes::from(b),
            ..fa.clone()
        };
        let d = bbox_diff(Some(&fa), &fb).unwrap();
        assert_eq!(
            d.regions,
            &[Rect {
                x: 0,
                y: 0,
                w: 8,
                h: 8
            }]
        );
    }
}
