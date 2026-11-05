//! The quality/scale steps a Viewer's frames are encoded at, best first.

use gui_ssh_geometry::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Step {
    /// JPEG quality.
    pub quality: u8,
    /// Encoded width and height as a percentage of the Target frame.
    pub scale: u8,
}

/// Best quality first. `ratio` is the typical encoded size relative to the first step (measured on
/// a video desktop, research 27: q50 is 0.75 of q75, 75 % scale 0.65, 50 % scale 0.35). Text stays
/// readable down to the last step; the Agent's screenshots do not use these.
pub const STEPS: [(Step, f64); 4] = [
    (Step { quality: 75, scale: 100 }, 1.0),
    (Step { quality: 60, scale: 100 }, 0.8),
    (Step { quality: 50, scale: 75 }, 0.5),
    (Step { quality: 50, scale: 50 }, 0.28),
];

#[cfg(test)]
pub const BEST: Step = STEPS[0].0;

impl Step {
    /// Pixel size of a frame of `full` size encoded at this step.
    pub fn size(self, full: Size) -> Size {
        if self.scale >= 100 {
            return full;
        }
        let part = |n: u32| (n * u32::from(self.scale) + 50) / 100;
        Size::new(part(full.width).max(1), part(full.height).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_keeps_the_frame_size_and_others_round() {
        let full = Size::new(1920, 1080);
        assert_eq!(BEST.size(full), full);
        assert_eq!(STEPS[2].0.size(full), Size::new(1440, 810));
        assert_eq!(STEPS[3].0.size(full), Size::new(960, 540));
        assert_eq!(STEPS[3].0.size(Size::new(1, 1)), Size::new(1, 1));
    }

    #[test]
    fn steps_get_strictly_smaller() {
        assert!(STEPS.windows(2).all(|w| w[0].1 > w[1].1));
    }
}
