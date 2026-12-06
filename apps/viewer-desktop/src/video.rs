use egui::{Color32, ColorImage, Pos2, Rect, Vec2};

#[derive(Clone, Copy)]
pub struct PictureArea {
    pub frame: Rect,
    pub visible: Rect,
}
impl From<Rect> for PictureArea {
    fn from(frame: Rect) -> Self {
        Self {
            frame,
            visible: frame,
        }
    }
}
impl PictureArea {
    pub fn new(area: Rect, pixels: Vec2, ppp: f32, scale: crate::attach::Scale) -> Self {
        let frame = match scale {
            crate::attach::Scale::Fit => fit(area, pixels),
            crate::attach::Scale::Native => Rect::from_center_size(area.center(), pixels / ppp),
        };
        Self {
            frame,
            visible: frame.intersect(area),
        }
    }
}
fn fit(area: Rect, frame: Vec2) -> Rect {
    Rect::from_center_size(
        area.center(),
        frame * (area.width() / frame.x).min(area.height() / frame.y),
    )
}
pub fn normalized(p: Pos2, r: Rect) -> (u16, u16) {
    let axis = |n: f32, lo: f32, len: f32| (((n - lo) / len).clamp(0., 1.) * 65535.).round() as u16;
    (
        axis(p.x, r.left(), r.width()),
        axis(p.y, r.top(), r.height()),
    )
}
pub struct Plane<'a> {
    pub data: &'a [u8],
    pub stride: usize,
}
impl Plane<'_> {
    fn row(&self, y: usize, w: usize) -> Option<&[u8]> {
        let i = y.checked_mul(self.stride)?;
        (self.stride >= w).then_some(())?;
        self.data.get(i..i.checked_add(w)?)
    }
}
pub fn convert([w, h]: [usize; 2], planes: [Plane<'_>; 3]) -> Option<ColorImage> {
    let [y, u, v] = planes;
    let mut pixels = Vec::with_capacity(w.checked_mul(h)?);
    for row in 0..h {
        let yr = y.row(row, w)?;
        let ur = u.row(row / 2, w.div_ceil(2))?;
        let vr = v.row(row / 2, w.div_ceil(2))?;
        for (col, &l) in yr.iter().enumerate() {
            let c = 298 * (i32::from(l) - 16) + 128;
            let d = i32::from(ur[col / 2]) - 128;
            let e = i32::from(vr[col / 2]) - 128;
            let byte = |x: i32| (x >> 8).clamp(0, 255) as u8;
            pixels.push(Color32::from_rgb(
                byte(c + 409 * e),
                byte(c - 100 * d - 208 * e),
                byte(c + 516 * d),
            ));
        }
    }
    Some(ColorImage::new([w, h], pixels))
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};
    #[test]
    fn picture_not_bars() {
        let r = fit(
            Rect::from_min_size(pos2(0., 0.), vec2(640., 480.)),
            vec2(1920., 1080.),
        );
        assert_eq!(r.min, pos2(0., 60.));
        assert_eq!(normalized(r.center(), r), (32768, 32768));
        assert_eq!(normalized(pos2(0., 0.), r), (0, 0));
        assert_eq!(normalized(pos2(640., 480.), r), (65535, 65535));
    }
    #[test]
    fn native_centers_and_clips_without_changing_input_coordinates() {
        let bounds = Rect::from_min_size(pos2(0., 12.), vec2(480., 320.));
        let native = PictureArea::new(bounds, vec2(1920., 1080.), 2., crate::attach::Scale::Native);
        assert_eq!(native.frame.size(), vec2(960., 540.));
        assert_eq!(native.visible, bounds);
        assert_eq!(normalized(native.visible.min, native.frame).0, 16384);
        let fit = PictureArea::new(bounds, vec2(1920., 1080.), 2., crate::attach::Scale::Fit);
        assert_eq!(fit.frame, fit.visible);
        assert_eq!(fit.frame.size(), vec2(480., 270.));
    }
    #[test]
    fn bt601_red_with_padding() {
        let result = convert(
            [1, 2],
            [
                Plane {
                    data: &[81, 0, 81],
                    stride: 2,
                },
                Plane {
                    data: &[90],
                    stride: 1,
                },
                Plane {
                    data: &[240],
                    stride: 1,
                },
            ],
        )
        .unwrap();
        assert_eq!(result.pixels, vec![Color32::from_rgb(255, 0, 0); 2]);
    }
}
