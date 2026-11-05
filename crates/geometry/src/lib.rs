//! Coordinate spaces and the mapping between them.
//!
//! Three spaces describe the same desktop area:
//! - **frame**: physical pixels of a captured PipeWire frame;
//! - **shot**: pixels of the (downscaled) screenshot an Agent sees;
//! - **screen**: compositor logical coordinates, where EIS absolute pointer events land.
//!
//! The Agent only ever sees shot coordinates; gui-ssh owns the conversion.

use thiserror::Error;

/// Width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Integer pixel rectangle (used for crops in frame space).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Rectangle in compositor logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ScreenRect {
    /// Normalized point (0..=1 on each axis, as the Viewer sends) -> screen point. Clamps.
    pub fn point_at(&self, nx: f64, ny: f64) -> (f32, f32) {
        let nx = nx.clamp(0.0, 1.0);
        let ny = ny.clamp(0.0, 1.0);
        // Regions are half-open ([x, x + width)), so keep the far edge just inside.
        let x = (self.x + nx * self.width).min(self.x + self.width - 0.5);
        let y = (self.y + ny * self.height).min(self.y + self.height - 0.5);
        (x as f32, y as f32)
    }
}

/// Integer rectangle in shot pixels, as the Agent sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotRect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl ShotRect {
    /// The pixel nearest the middle, always inside the rect.
    pub fn center(&self) -> [i64; 2] {
        [self.x + self.width / 2, self.y + self.height / 2]
    }
}

/// Default bound for Agent screenshots: Anthropic recommends ~1280x800 for desktop use.
pub const MAX_SHOT: Size = Size::new(1280, 800);

#[derive(Debug, Error, PartialEq)]
pub enum GeometryError {
    #[error("coordinate ({x}, {y}) is outside the {width}x{height} screenshot")]
    OutOfBounds { x: i64, y: i64, width: u32, height: u32 },
    #[error("region [{0}, {1}, {2}, {3}] is empty or inverted; expected [x0, y0, x1, y1] with x0 < x1 and y0 < y1")]
    BadRegion(i64, i64, i64, i64),
}

/// Largest size with `source`'s aspect ratio that fits inside `bounds`. Never upscales.
pub fn fit_within(source: Size, bounds: Size) -> Size {
    if source.width <= bounds.width && source.height <= bounds.height {
        return source;
    }
    let scale = f64::min(
        bounds.width as f64 / source.width as f64,
        bounds.height as f64 / source.height as f64,
    );
    Size {
        width: ((source.width as f64 * scale).round() as u32).max(1),
        height: ((source.height as f64 * scale).round() as u32).max(1),
    }
}

/// Maps between shot, frame, and screen spaces for one frame size and one screen region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapper {
    frame: Size,
    shot: Size,
    screen: ScreenRect,
}

impl Mapper {
    pub fn new(frame: Size, screen: ScreenRect, max_shot: Size) -> Self {
        Self { frame, shot: fit_within(frame, max_shot), screen }
    }

    /// Size of the screenshot the Agent sees.
    pub fn shot(&self) -> Size {
        self.shot
    }

    pub fn frame(&self) -> Size {
        self.frame
    }

    /// Shot pixel -> screen point, aimed at the pixel's centre.
    pub fn shot_to_screen(&self, x: i64, y: i64) -> Result<(f32, f32), GeometryError> {
        let (w, h) = (self.shot.width as i64, self.shot.height as i64);
        if !(0..w).contains(&x) || !(0..h).contains(&y) {
            return Err(GeometryError::OutOfBounds { x, y, width: self.shot.width, height: self.shot.height });
        }
        Ok(self.normalized_to_screen((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64))
    }

    /// Screen point -> shot point. The inverse of [`Self::shot_to_screen`] up to pixel-centre
    /// aiming; not clamped, so points outside the screen map outside the shot.
    pub fn screen_to_shot(&self, x: f64, y: f64) -> (f64, f64) {
        let nx = (x - self.screen.x) / self.screen.width;
        let ny = (y - self.screen.y) / self.screen.height;
        (nx * self.shot.width as f64, ny * self.shot.height as f64)
    }

    /// Screen rectangle -> the smallest shot-pixel rectangle covering it, clipped to the
    /// screenshot. `None` when nothing of it is on screen.
    pub fn screen_rect_to_shot(&self, rect: ScreenRect) -> Option<ShotRect> {
        if !(rect.width > 0.0 && rect.height > 0.0) {
            return None;
        }
        let (x0, y0) = self.screen_to_shot(rect.x, rect.y);
        let (x1, y1) = self.screen_to_shot(rect.x + rect.width, rect.y + rect.height);
        let (w, h) = (self.shot.width as f64, self.shot.height as f64);
        let (left, top) = (x0.floor().max(0.0), y0.floor().max(0.0));
        let (right, bottom) = (x1.ceil().min(w), y1.ceil().min(h));
        if !(right > left && bottom > top) {
            return None;
        }
        Some(ShotRect { x: left as i64, y: top as i64, width: (right - left) as i64, height: (bottom - top) as i64 })
    }

    /// Normalized point (0..=1 on each axis) -> screen point. Clamps.
    pub fn normalized_to_screen(&self, nx: f64, ny: f64) -> (f32, f32) {
        self.screen.point_at(nx, ny)
    }

    /// Shot-space region `[x0, y0, x1, y1]` -> frame-space crop, clamped to the frame.
    pub fn shot_region_to_frame(&self, region: [i64; 4]) -> Result<PixelRect, GeometryError> {
        let [x0, y0, x1, y1] = region;
        let sw = self.shot.width as i64;
        let sh = self.shot.height as i64;
        let (cx0, cy0, cx1, cy1) = (x0.clamp(0, sw), y0.clamp(0, sh), x1.clamp(0, sw), y1.clamp(0, sh));
        if cx0 >= cx1 || cy0 >= cy1 {
            return Err(GeometryError::BadRegion(x0, y0, x1, y1));
        }
        let fx = self.frame.width as f64 / sw as f64;
        let fy = self.frame.height as f64 / sh as f64;
        let left = (cx0 as f64 * fx).floor() as u32;
        let top = (cy0 as f64 * fy).floor() as u32;
        let right = ((cx1 as f64 * fx).ceil() as u32).min(self.frame.width);
        let bottom = ((cy1 as f64 * fy).ceil() as u32).min(self.frame.height);
        Ok(PixelRect { x: left, y: top, width: right - left, height: bottom - top })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Size = Size::new(1920, 1080);

    fn screen(width: f64, height: f64) -> ScreenRect {
        ScreenRect { x: 0.0, y: 0.0, width, height }
    }

    #[test]
    fn fit_within_downscales_preserving_aspect() {
        assert_eq!(fit_within(FHD, MAX_SHOT), Size::new(1280, 720));
        assert_eq!(fit_within(Size::new(2560, 1600), MAX_SHOT), Size::new(1280, 800));
        assert_eq!(fit_within(Size::new(1080, 1920), MAX_SHOT), Size::new(450, 800));
    }

    #[test]
    fn fit_within_never_upscales() {
        assert_eq!(fit_within(Size::new(1024, 768), MAX_SHOT), Size::new(1024, 768));
    }

    #[test]
    fn shot_corners_map_inside_screen() {
        let m = Mapper::new(FHD, screen(1920.0, 1080.0), MAX_SHOT);
        assert_eq!(m.shot_to_screen(0, 0).unwrap(), (0.75, 0.75));
        assert_eq!(m.shot_to_screen(1279, 719).unwrap(), (1919.25, 1079.25));
    }

    #[test]
    fn shot_maps_to_logical_screen_under_fractional_scaling() {
        // 1920x1080 panel at 125% scale: compositor logical size is 1536x864.
        let m = Mapper::new(FHD, screen(1536.0, 864.0), MAX_SHOT);
        let (x, y) = m.shot_to_screen(640, 360).unwrap();
        assert!((x - 768.6).abs() < 0.01 && (y - 432.6).abs() < 0.01, "{x},{y}");
    }

    #[test]
    fn screen_offset_is_applied() {
        let m = Mapper::new(FHD, ScreenRect { x: 1920.0, y: 0.0, width: 1920.0, height: 1080.0 }, MAX_SHOT);
        assert_eq!(m.shot_to_screen(0, 0).unwrap(), (1920.75, 0.75));
    }

    #[test]
    fn out_of_bounds_shot_point_is_rejected() {
        let m = Mapper::new(FHD, screen(1920.0, 1080.0), MAX_SHOT);
        assert!(matches!(m.shot_to_screen(1280, 10), Err(GeometryError::OutOfBounds { .. })));
        assert!(matches!(m.shot_to_screen(-1, 10), Err(GeometryError::OutOfBounds { .. })));
    }

    #[test]
    fn screen_to_shot_inverts_shot_to_screen_under_fractional_scaling() {
        let m = Mapper::new(FHD, screen(1536.0, 864.0), MAX_SHOT);
        // Logical (768, 432) is the middle of the 1536x864 screen: middle of the 1280x720 shot.
        assert_eq!(m.screen_to_shot(768.0, 432.0), (640.0, 360.0));
        let (sx, sy) = m.shot_to_screen(100, 200).unwrap();
        let (x, y) = m.screen_to_shot(f64::from(sx), f64::from(sy));
        assert!((x - 100.5).abs() < 0.01 && (y - 200.5).abs() < 0.01, "{x},{y}");
    }

    #[test]
    fn screen_to_shot_honours_the_screen_offset() {
        let m = Mapper::new(FHD, ScreenRect { x: 1920.0, y: 0.0, width: 1920.0, height: 1080.0 }, MAX_SHOT);
        assert_eq!(m.screen_to_shot(1920.0, 0.0), (0.0, 0.0));
        assert_eq!(m.screen_to_shot(2880.0, 540.0), (640.0, 360.0));
    }

    #[test]
    fn rect_maps_to_covering_shot_pixels_and_centres() {
        // Konsole-like window at logical (437,119) 911x552 on a 1536x864 screen.
        let m = Mapper::new(FHD, screen(1536.0, 864.0), MAX_SHOT);
        let r = m.screen_rect_to_shot(ScreenRect { x: 437.0, y: 119.0, width: 911.0, height: 552.0 }).unwrap();
        assert_eq!(r, ShotRect { x: 364, y: 99, width: 760, height: 461 });
        assert_eq!(r.center(), [744, 329]);
    }

    #[test]
    fn rect_is_clipped_to_the_shot_and_empty_rects_vanish() {
        let m = Mapper::new(FHD, screen(1536.0, 864.0), MAX_SHOT);
        let r = m.screen_rect_to_shot(ScreenRect { x: -50.0, y: 800.0, width: 200.0, height: 200.0 }).unwrap();
        assert_eq!((r.x, r.y), (0, 666));
        assert_eq!((r.x + r.width, r.y + r.height), (125, 720));
        assert!(m.screen_rect_to_shot(ScreenRect { x: 2000.0, y: 0.0, width: 10.0, height: 10.0 }).is_none());
        assert!(m.screen_rect_to_shot(ScreenRect { x: 10.0, y: 10.0, width: 0.0, height: 5.0 }).is_none());
    }

    #[test]
    fn normalized_clamps_and_stays_inside() {
        let m = Mapper::new(FHD, screen(1920.0, 1080.0), MAX_SHOT);
        assert_eq!(m.normalized_to_screen(1.5, -1.0), (1919.5, 0.0));
        assert_eq!(m.normalized_to_screen(0.5, 0.5), (960.0, 540.0));
    }

    #[test]
    fn zoom_region_maps_to_full_resolution_crop() {
        let m = Mapper::new(FHD, screen(1920.0, 1080.0), MAX_SHOT);
        let crop = m.shot_region_to_frame([100, 50, 300, 150]).unwrap();
        assert_eq!(crop, PixelRect { x: 150, y: 75, width: 300, height: 150 });
    }

    #[test]
    fn zoom_region_is_clamped_and_validated() {
        let m = Mapper::new(FHD, screen(1920.0, 1080.0), MAX_SHOT);
        let crop = m.shot_region_to_frame([1200, 700, 2000, 2000]).unwrap();
        assert_eq!(crop, PixelRect { x: 1800, y: 1050, width: 120, height: 30 });
        assert!(m.shot_region_to_frame([10, 10, 10, 20]).is_err());
        assert!(m.shot_region_to_frame([50, 10, 20, 20]).is_err());
    }
}
