//! A whole-screen sheet to paint a menu on: shapes into its pixels, and Windows' own letters
//! over them.
//!
//! Unlike the panels' [`crate::canvas`] (small pictures, letters drawn large and averaged
//! down), a sheet is as large as the output and its letters are set straight into it by GDI at
//! the size shown, a page of text at a time. The pixels are GDI's own (blue first), and GDI
//! leaves the fourth byte of every pixel a letter touched at 0; [`Sheet::finish`] turns the
//! sheet into the overlay's straight-alpha picture and makes those solid.
//!
//! A shape is given by its distance function, so every edge is smoothed the same way
//! ([`Sheet::shape`]); the few shapes a menu needs are written on top of that.

use std::collections::HashMap;

use windows_sys::Win32::Graphics::Gdi as gdi;

/// A colour: red, green, blue.
pub type Rgb = (u8, u8, u8);
/// A font: its face, its height in pixels, its weight.
pub type Font = (&'static str, u32, i32);

/// The face every text is set in when the language is Chinese (the Latin faces have no such
/// letters, and Windows' stand-ins for them differ from one text to the next).
const CHINESE_FACE: &str = "Microsoft YaHei UI";

/// `b` over `a` by `t`.
/// Added to a font's weight: the face leaned (GDI's italic, or its slant where the face has none).
pub const ITALIC: i32 = 1 << 16;

pub fn mix(a: u8, b: u8, t: f32) -> u8 {
    // (Rounded by the half added and the cast, which stops at 0 and 255: no `round` call, a
    // library call on a plain x86-64 target, and a sheet is millions of these.)
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t + 0.5) as u8
}

pub fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

/// The measures of a 1920 x 1080 reference scaled into the sheet: `k` sheet pixels to a
/// reference one, and the corner of the 16:9 area in the sheet's middle.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub k: f32,
    pub ox: f32,
    pub oy: f32,
    /// The text's own scale (letters and key prompts, not the layout).
    pub text: f32,
}

impl Geo {
    /// For a sheet `w` x `h` with the text scaled by `text`.
    pub fn of(w: u32, h: u32, text: f32) -> Geo {
        let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
        Geo { k, ox: (w as f32 - 1920.0 * k) / 2.0, oy: (h as f32 - 1080.0 * k) / 2.0, text }
    }
    pub fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    pub fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    pub fn s(&self, v: f32) -> f32 {
        v * self.k
    }
    /// A letter height of `v` reference pixels, in sheet pixels (8 at the least).
    pub fn px(&self, v: f32) -> u32 {
        (v * self.k * self.text).round().max(8.0) as u32
    }
}

/// The sheet: a memory device context with a 32-bit picture of its own, and the fonts made so
/// far.
pub struct Sheet {
    dc: gdi::HDC,
    bitmap: gdi::HBITMAP,
    before: gdi::HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
    fonts: HashMap<Font, gdi::HFONT>,
    chinese: bool,
}

impl Sheet {
    /// A clear sheet `w` x `h`; none if Windows gives no picture of that size.
    pub fn new(w: u32, h: u32, chinese: bool) -> Option<Sheet> {
        // SAFETY: a memory DC and a DIB section of our own, given back in `drop`; the header is
        // zeroed and then filled as the call asks.
        unsafe {
            let dc = gdi::CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: gdi::BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<gdi::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            // (Negative: the first row is the top one.)
            info.bmiHeader.biHeight = -(h as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = gdi::BI_RGB;
            let mut bits = std::ptr::null_mut();
            let bitmap = gdi::CreateDIBSection(dc, &info, gdi::DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                gdi::DeleteDC(dc);
                return None;
            }
            let before = gdi::SelectObject(dc, bitmap);
            gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
            Some(Sheet { dc, bitmap, before, bits: bits.cast(), w: w as i32, h: h as i32, fonts: HashMap::new(), chinese })
        }
    }

    /// The pixels, four bytes each: blue, green, red, how solid.
    pub fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, ours while the sheet lives; what GDI has still to
        // draw is drawn first.
        unsafe {
            gdi::GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> gdi::HFONT {
        let face = if self.chinese { CHINESE_FACE } else { face };
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let (weight, italic) = (weight & !ITALIC, u32::from(weight & ITALIC != 0));
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // SAFETY: a font of our own, deleted in `drop`; the name ends with a zero.
            unsafe {
                gdi::CreateFontW(
                    -(px as i32),
                    0,
                    0,
                    0,
                    weight,
                    italic,
                    0,
                    0,
                    u32::from(gdi::DEFAULT_CHARSET),
                    0,
                    0,
                    u32::from(gdi::ANTIALIASED_QUALITY),
                    0,
                    name.as_ptr(),
                )
            }
        })
    }

    /// How wide `text` is in `font`, in pixels.
    pub fn width(&mut self, text: &str, font: Font) -> f32 {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        // SAFETY: our DC and font; the text and the size are ours.
        unsafe {
            gdi::SelectObject(self.dc, f);
            gdi::GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// `text` at `x` with its top at `top`.
    pub fn text_at(&mut self, x: f32, top: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            gdi::SelectObject(self.dc, f);
            gdi::SetTextColor(self.dc, u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
            gdi::TextOutW(self.dc, x.round() as i32, top.round() as i32, wide.as_ptr(), wide.len() as i32);
        }
    }

    /// `text` cut with "…" to fit `room`.
    pub fn fitted(&mut self, text: &str, font: Font, room: f32) -> String {
        if self.width(text, font) <= room {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let cut = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&cut, font) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// `text` broken into lines no wider than `room`: at its spaces, or anywhere between
    /// letters where it is written without them (Chinese, Japanese).
    pub fn wrap(&mut self, text: &str, font: Font, room: f32) -> Vec<String> {
        let unspaced = text.chars().any(|c| victyx_core::i18n::char_width(c) > 1);
        let pieces: Vec<String> =
            if unspaced { text.chars().map(String::from).collect() } else { text.split_whitespace().map(|w| format!("{w} ")).collect() };
        let mut lines = Vec::new();
        let mut line = String::new();
        for piece in pieces {
            let longer = format!("{line}{piece}");
            if !line.is_empty() && self.width(longer.trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line = piece;
            } else {
                line = longer;
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }

    /// `rgb` over the pixel `(x, y)` of `px` (a sheet `w` x `h`) by `a`; `solid`: the pixel
    /// becomes as solid as that much of it.
    #[allow(clippy::too_many_arguments)]
    pub fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        if a >= 1.0 && solid {
            // Whole and solid: nothing to mix.
            p.copy_from_slice(&[b, g, r, 255]);
            return;
        }
        p[0] = mix(p[0], b, a);
        p[1] = mix(p[1], g, a);
        p[2] = mix(p[2], r, a);
        if solid {
            // (0 is a letter's pixel, solid already.)
            let old = if p[3] == 0 { 255.0 } else { f32::from(p[3]) };
            p[3] = ((old + (255.0 - old) * a + 0.5) as u8).max(1);
        }
    }

    /// A rectangle, its edges at parts of pixels covering them by that part.
    #[allow(clippy::too_many_arguments)]
    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: Rgb, a: f32, solid: bool) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let rows = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let columns = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, a * columns * rows, solid);
            }
        }
    }

    /// A shape by its signed distance (negative inside) over its box, smoothed at the edge.
    pub fn shape(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a: f32, solid: bool, distance: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - distance(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb) {
        self.shape((cx - r, cy - r, cx + r, cy + r), rgb, 1.0, true, |px, py| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r);
    }

    /// A circle's line `t` thick, its middle `r` from the centre.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, rgb: Rgb) {
        self.shape((cx - r - t, cy - r - t, cx + r + t, cy + r + t), rgb, 1.0, true, |px, py| {
            (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - t / 2.0
        });
    }

    /// A line `t` thick with round ends.
    pub fn line(&mut self, (ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32, rgb: Rgb) {
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = t / 2.0;
        let around = (ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r);
        self.shape(around, rgb, 1.0, true, |px, py| {
            let along = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
            ((px - ax - along * dx).powi(2) + (py - ay - along * dy).powi(2)).sqrt() - r
        });
    }

    /// A chevron pointing left or right, its middle at `(x, y)`, `h` high.
    pub fn chevron(&mut self, x: f32, y: f32, h: f32, right: bool, rgb: Rgb) {
        let w = h * 0.45 * if right { 1.0 } else { -1.0 };
        let t = (h * 0.13).max(1.4);
        self.line((x - w / 2.0, y - h / 2.0), (x + w / 2.0, y), t, rgb);
        self.line((x + w / 2.0, y), (x - w / 2.0, y + h / 2.0), t, rgb);
    }

    /// The sheet as the overlay's picture: red first, the letters' pixels (left at 0 by GDI)
    /// solid.
    pub fn finish(mut self) -> Vec<[u8; 4]> {
        self.px().chunks_exact(4).map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]).collect()
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: what `new` and `font` made; the picture is taken out of the DC before it and
        // the fonts are deleted, and none is used after.
        unsafe {
            gdi::SelectObject(self.dc, self.before);
            for &font in self.fonts.values() {
                gdi::DeleteObject(font);
            }
            gdi::DeleteObject(self.bitmap);
            gdi::DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_solid_pixel_is_stored_and_a_part_is_mixed() {
        let mut px = vec![0u8; 8];
        Sheet::put(&mut px, 2, 1, 0, 0, (10, 20, 30), 1.0, true);
        assert_eq!(px[..4], [30, 20, 10, 255]);
        px[4..8].copy_from_slice(&[0, 0, 0, 100]);
        Sheet::put(&mut px, 2, 1, 1, 0, (200, 200, 200), 0.5, true);
        assert_eq!(px[4..8], [100, 100, 100, 178]);
        // Outside the sheet: nothing.
        Sheet::put(&mut px, 2, 1, 2, 0, (1, 1, 1), 1.0, true);
        Sheet::put(&mut px, 2, 1, 0, -1, (1, 1, 1), 1.0, true);
        assert_eq!(px[..4], [30, 20, 10, 255]);
    }

    #[test]
    fn the_reference_sits_in_the_middle_of_a_wider_sheet() {
        let g = Geo::of(3440, 1440, 1.0);
        assert!((g.k - 1440.0 / 1080.0).abs() < 1e-6);
        assert!((g.x(0.0) - 440.0).abs() < 0.01 && g.y(0.0) == 0.0);
        assert_eq!(g.px(3.0), 8);
    }

    #[test]
    fn a_text_is_cut_or_broken_to_its_room() {
        let Some(mut s) = Sheet::new(64, 64, false) else { return };
        let font: Font = ("Segoe UI", 20, 400);
        let whole = s.width("A long text that does not fit", font);
        assert!(whole > 100.0);
        let cut = s.fitted("A long text that does not fit", font, 100.0);
        assert!(cut.ends_with('…') && s.width(&cut, font) <= 100.0);
        let lines = s.wrap("A long text that does not fit", font, 100.0);
        assert!(lines.len() > 1 && lines.iter().all(|l| s.width(l, font) <= 100.0));
        assert_eq!(lines.join(" "), "A long text that does not fit");
    }
}
