//! "Did the screen meaningfully change?" on coarse grayscale thumbnails of captured frames.
//!
//! A frame (or a region of it) is reduced to a grid of cells, each the mean luma of the
//! pixels it covers. Cells are a fixed number of frame pixels wide, so a region is judged on
//! the same scale as the whole screen. Comparing grids instead of pixels makes the verdict
//! cheap and blind to sub-cell detail such as a blinking text cursor.

use gui_ssh_capture::{Frame, PixelOrder};
use gui_ssh_geometry::{PixelRect, Size};

/// Cells across a whole frame; a cell is `ceil(frame width / GRID_COLUMNS)` pixels square
/// (30 px on a 1920 px wide screen).
const GRID_COLUMNS: u32 = 64;

/// Smallest mean-luma difference (0-255) that makes a cell "changed". A text cursor is about
/// 2x20 px in a 30x30 px cell: black on white moves that cell's mean by roughly 14-17 levels,
/// and a pointer arrow by less, so both stay below this. A window, dialog, menu, or a line
/// of new text moves several cells by well over it.
const CELL_DELTA: u8 = 24;

/// Cells that must change at once for the screen to count as "changed". Two means one cell
/// that flickers (cursor straddling a boundary, a clock digit) is not enough, while a new
/// word or any widget does it. Capped at the number of cells in a region, so a region as
/// small as one cell still reports a single big change.
const MIN_CHANGED_CELLS: usize = 2;

/// Mean-luma difference that counts as "still moving" while waiting for the screen to settle.
/// Far lower than [`CELL_DELTA`]: fades and slides change cells a little per frame.
const ACTIVITY_DELTA: u8 = 6;

/// Mean-luma grid of one frame or region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumb {
    frame: Size,
    crop: PixelRect,
    cols: usize,
    cells: Vec<u8>,
}

impl Thumb {
    /// Grid for `crop` (frame pixels; the whole frame if `None`).
    pub fn of(frame: &Frame, crop: Option<PixelRect>) -> Self {
        let full = PixelRect { x: 0, y: 0, width: frame.size.width, height: frame.size.height };
        let crop = crop.unwrap_or(full);
        let cell = cell_px(frame.size.width);
        let cols = crop.width.div_ceil(cell) as usize;
        let rows = crop.height.div_ceil(cell) as usize;
        let mut sums = vec![0u32; cols * rows];
        let stride = frame.size.width as usize * 4;
        let (wr, wg, wb) = luma_weights(frame.order);
        for y in crop.y..crop.y + crop.height {
            let start = y as usize * stride + crop.x as usize * 4;
            let row = &frame.pixels[start..start + crop.width as usize * 4];
            let sums_row = &mut sums[((y - crop.y) / cell) as usize * cols..][..cols];
            for (sum, run) in sums_row.iter_mut().zip(row.chunks(cell as usize * 4)) {
                *sum += run
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| (wr * p[0] as u32 + wg * p[1] as u32 + wb * p[2] as u32) >> 8)
                    .sum::<u32>();
            }
        }
        let cells = sums
            .iter()
            .enumerate()
            .map(|(i, &sum)| {
                let (cx, cy) = ((i % cols) as u32, (i / cols) as u32);
                let w = cell.min(crop.width - cx * cell);
                let h = cell.min(crop.height - cy * cell);
                (sum / (w * h)) as u8
            })
            .collect();
        Self { frame: frame.size, crop, cols, cells }
    }

    /// True when the screen changed enough to matter, per [`CELL_DELTA`] and [`MIN_CHANGED_CELLS`].
    pub fn changed_from(&self, before: &Self) -> bool {
        match self.changed_cells(before, CELL_DELTA) {
            None => true,
            Some(n) => n >= MIN_CHANGED_CELLS.min(self.cells.len()),
        }
    }

    /// True when anything moved by [`ACTIVITY_DELTA`]; used to decide the screen has settled.
    pub fn active_since(&self, before: &Self) -> bool {
        self.changed_cells(before, ACTIVITY_DELTA).is_none_or(|n| n > 0)
    }

    /// Cells whose mean moved by at least `delta`; `None` when the grids are not comparable
    /// (resolution or region changed), which callers treat as a change.
    fn changed_cells(&self, before: &Self, delta: u8) -> Option<usize> {
        if self.frame != before.frame || self.crop != before.crop || self.cols != before.cols {
            return None;
        }
        Some(self.cells.iter().zip(&before.cells).filter(|(a, b)| a.abs_diff(**b) >= delta).count())
    }
}

fn cell_px(frame_width: u32) -> u32 {
    frame_width.div_ceil(GRID_COLUMNS).max(1)
}

/// Fixed-point (sum 256) Rec. 601 weights for the first, second, and third byte of a pixel.
fn luma_weights(order: PixelOrder) -> (u32, u32, u32) {
    match order {
        PixelOrder::Bgrx => (29, 150, 77),
        PixelOrder::Rgbx => (77, 150, 29),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 1920;
    const H: u32 = 1080;

    /// Gray frame at `level` with filled rectangles `(x, y, w, h, level)` painted on top.
    fn frame(level: u8, rects: &[(u32, u32, u32, u32, u8)]) -> Frame {
        let mut pixels = [level, level, level, 0].repeat((W * H) as usize);
        for &(x, y, w, h, v) in rects {
            for row in y..y + h {
                for col in x..x + w {
                    let i = ((row * W + col) * 4) as usize;
                    pixels[i..i + 3].fill(v);
                }
            }
        }
        Frame { size: Size::new(W, H), order: PixelOrder::Bgrx, pixels, seq: 1 }
    }

    fn thumb(f: &Frame) -> Thumb {
        Thumb::of(f, None)
    }

    #[test]
    fn identical_frames_are_unchanged_and_inactive() {
        let (a, b) = (thumb(&frame(200, &[])), thumb(&frame(200, &[])));
        assert!(!b.changed_from(&a));
        assert!(!b.active_since(&a));
    }

    #[test]
    fn blinking_text_cursor_is_ignored() {
        // 2x20 px black caret on white: the realistic worst case for a single cell.
        let off = thumb(&frame(255, &[]));
        let on = thumb(&frame(255, &[(500, 400, 2, 20, 0)]));
        assert!(!on.changed_from(&off), "cursor must not count as a change");
        assert!(on.active_since(&off), "but it is still screen activity for settling");
    }

    #[test]
    fn a_wider_caret_straddling_two_cells_is_still_ignored() {
        let off = thumb(&frame(255, &[]));
        let on = thumb(&frame(255, &[(29, 400, 3, 24, 0)])); // crosses the 30 px cell edge
        assert!(!on.changed_from(&off));
    }

    #[test]
    fn a_new_window_is_a_change() {
        let before = thumb(&frame(255, &[]));
        let after = thumb(&frame(255, &[(300, 200, 600, 400, 40)]));
        assert!(after.changed_from(&before));
    }

    #[test]
    fn a_line_of_new_text_is_a_change() {
        // ~20 glyph-sized dark blobs in a row on white.
        let blobs: Vec<_> = (0..20).map(|i| (200 + i * 12, 300, 8, 14, 0)).collect();
        let before = thumb(&frame(255, &[]));
        let after = thumb(&frame(255, &blobs));
        assert!(after.changed_from(&before));
    }

    #[test]
    fn a_single_flickering_cell_is_not_a_change() {
        let before = thumb(&frame(255, &[]));
        let after = thumb(&frame(255, &[(0, 0, 30, 30, 0)])); // exactly one cell goes black
        assert!(!after.changed_from(&before));
    }

    #[test]
    fn slow_fade_is_activity_but_not_yet_a_change() {
        let before = thumb(&frame(200, &[]));
        let after = thumb(&frame(190, &[]));
        assert!(after.active_since(&before));
        assert!(!after.changed_from(&before));
    }

    #[test]
    fn region_is_judged_on_the_same_cell_scale() {
        // A 200x30 field containing a caret: cells stay 30 px, so the caret stays invisible.
        let crop = PixelRect { x: 450, y: 395, width: 200, height: 30 };
        let off = Thumb::of(&frame(255, &[]), Some(crop));
        let on = Thumb::of(&frame(255, &[(500, 400, 2, 20, 0)]), Some(crop));
        assert!(!on.changed_from(&off));
        // But typing a whole word into it is seen.
        let word: Vec<_> = (0..8).map(|i| (460 + i * 12, 400, 9, 16, 0)).collect();
        assert!(Thumb::of(&frame(255, &word), Some(crop)).changed_from(&off));
    }

    #[test]
    fn change_outside_the_region_is_not_seen() {
        let crop = PixelRect { x: 0, y: 0, width: 300, height: 300 };
        let before = Thumb::of(&frame(255, &[]), Some(crop));
        let after = Thumb::of(&frame(255, &[(1000, 600, 400, 300, 0)]), Some(crop));
        assert!(!after.changed_from(&before));
    }

    #[test]
    fn a_region_of_one_cell_reports_a_big_change() {
        let crop = PixelRect { x: 100, y: 100, width: 20, height: 20 };
        let before = Thumb::of(&frame(255, &[]), Some(crop));
        let after = Thumb::of(&frame(255, &[(100, 100, 20, 20, 0)]), Some(crop));
        assert!(after.changed_from(&before));
    }

    #[test]
    fn resolution_change_counts_as_change() {
        let small = Frame { size: Size::new(64, 32), order: PixelOrder::Bgrx, pixels: vec![0; 64 * 32 * 4], seq: 2 };
        assert!(Thumb::of(&small, None).changed_from(&thumb(&frame(0, &[]))));
    }

    #[test]
    fn channel_order_changes_luma_weights() {
        // Pure blue in BGRx is dark (luma 29/256); the same bytes read as RGBx are bright red-ish.
        let px = [255, 0, 0, 0].repeat(64 * 64);
        let mk = |order| Frame { size: Size::new(64, 64), order, pixels: px.clone(), seq: 1 };
        assert!(Thumb::of(&mk(PixelOrder::Bgrx), None).cells[0] < 40);
        assert!(Thumb::of(&mk(PixelOrder::Rgbx), None).cells[0] > 60);
    }
}
