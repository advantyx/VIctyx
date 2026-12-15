//! VIctyx's own picture of the settings menu: what it shows is handed in as a [`View`] (the
//! engine's menu reads its rows, values and words from its state); this file is how they are
//! laid out and drawn.
//!
//! The layout is the launcher's, so the two read as one program: a rail at
//! the left with the name and every tab in sight at once (no strip to slide
//! through), the tab's rows in the middle, a panel at the right that says
//! what the row picked does, and the keys along the foot. The colours are the
//! launcher's and the performance panels' (`crate::capsule`): near-black violet
//! grounds, and the violet to magenta to orange gradient wherever something is
//! picked, on or current. Rows are apart by room, not each in a box of its own.
//!
//! The menu floats over the game: a plate with two corners cut, as the performance panels
//! are, in the middle of the output ([`window`]). Measures are those of a 1920 x 1080
//! reference scaled into that plate ([`Geo`]), on a [`crate::sheet`] of its size.

use crate::sheet::{Font, Geo, ITALIC, Rgb, Sheet as Canvas, mix_rgb};

/// A row's control at the right of the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    /// Off or on, as a switch.
    Switch(bool),
    /// One of a list: the value, its place ("2 / 5") and both arrows.
    Choice,
}

/// A line of the list as it is laid out.
#[derive(Clone, Debug)]
pub enum Line {
    Heading(String),
    Row { label: String, value: String, values: Vec<String>, control: Control, dim: bool, pending: bool },
}

/// What the picture shows: plain texts and places, read from the menu's state under its lock,
/// so that the painting needs nothing of it.
#[derive(Clone, Debug)]
pub struct View {
    pub chinese: bool,
    pub russian: bool,
    pub title: String,
    pub tabs: Vec<String>,
    pub tab: usize,
    pub lines: Vec<Line>,
    /// By line: whether its row's value is another than its default (a line not listed is not).
    pub changed: Vec<bool>,
    /// By tab: whether any of its rows is.
    pub tabs_changed: Vec<bool>,
    pub picked: usize,
    pub help_title: String,
    pub help_text: String,
    pub options: Vec<(String, bool)>,
    /// The option the cursor is on while a value is chosen from the list.
    pub choosing: Option<usize>,
    pub notes: Vec<String>,
    pub foot_note: Option<String>,
    pub pad: bool,
    pub ask_reset: bool,
    /// How see-through the menu is, in percent.
    pub see: u8,
    /// The text's own scale (letters and button prompts, not the layout).
    pub text: f32,
    pub words: Words,
    /// Drawn as VIctyx's own picture ([`paint`]), not the base's.
    pub victyx: bool,
}

/// The look's own words in the language shown.
#[derive(Clone, Debug)]
pub struct Words {
    pub options: String,
    pub buttons: [(String, char); 5],
    pub reset_title: String,
    pub reset_text: String,
    pub yes: String,
    pub no: String,
}

/// A box of the picture, in its pixels: left, top, right, bottom.
pub type Rect = (f32, f32, f32, f32);

/// Where the picture's parts a mouse can point at were drawn: gathered as they are painted, so
/// that what a click means is read off the very picture the player sees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// The output's size, in whose pixels the parts are.
    pub size: (u32, u32),
    /// The tabs in the rail, in their order.
    pub tabs: Vec<Rect>,
    /// The rows shown, each with its place among the tab's rows (headings not counted).
    pub rows: Vec<(usize, Rect)>,
    /// The arrows of the row picked, where it has them: the one back, the one on.
    pub arrows: Option<(Rect, Rect)>,
    /// The options listed beside the rows, in their order.
    pub options: Vec<Rect>,
    /// The foot's buttons, each with its key's letter (as [`Words::buttons`]).
    pub buttons: Vec<(char, Rect)>,
    /// While the reset is asked: yes and no. Nothing else is pointed at then.
    pub asked: Option<(Rect, Rect)>,
}

/// What a point of the picture is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    /// A row, by its place among the tab's rows.
    Row(usize),
    /// The picked row's arrow back, and its arrow on.
    Back,
    On,
    Option(usize),
    /// A button of the foot, by its key's letter.
    Button(char),
    Yes,
    No,
}

impl Places {
    /// Moves every part by `dx`, `dy`: from the picture's own corner to its place on the output.
    fn move_by(&mut self, dx: f32, dy: f32) {
        let rows = self.rows.iter_mut().map(|r| &mut r.1);
        let buttons = self.buttons.iter_mut().map(|b| &mut b.1);
        let pairs = [&mut self.arrows, &mut self.asked].into_iter().flatten().flat_map(|(a, b)| [a, b]);
        for b in self.tabs.iter_mut().chain(rows).chain(&mut self.options).chain(buttons).chain(pairs) {
            *b = (b.0 + dx, b.1 + dy, b.2 + dx, b.3 + dy);
        }
    }

    /// What the point `x`, `y` of the picture is on.
    pub fn at(&self, x: f32, y: f32) -> Option<Hit> {
        let within = |b: &Rect| x >= b.0 && x < b.2 && y >= b.1 && y < b.3;
        if let Some((yes, no)) = &self.asked {
            return if within(yes) {
                Some(Hit::Yes)
            } else if within(no) {
                Some(Hit::No)
            } else {
                None
            };
        }
        // (The arrows lie in their row: asked first.)
        if let Some((back, on)) = &self.arrows {
            if within(back) {
                return Some(Hit::Back);
            }
            if within(on) {
                return Some(Hit::On);
            }
        }
        if let Some(i) = self.tabs.iter().position(within) {
            return Some(Hit::Tab(i));
        }
        if let Some((row, _)) = self.rows.iter().find(|(_, b)| within(b)) {
            return Some(Hit::Row(*row));
        }
        if let Some(i) = self.options.iter().position(within) {
            return Some(Hit::Option(i));
        }
        self.buttons.iter().find(|(_, b)| within(b)).map(|(key, _)| Hit::Button(*key))
    }

    /// As [`Places::at`], for a point given as shares of the picture's width and height.
    /// Whether the point at the shares `x`, `y` is over the rail of the tabs: beside or between
    /// them, from the first tab's top to the last one's foot. The wheel turns the tabs there.
    pub fn over_rail(&self, x: f32, y: f32) -> bool {
        let (px, py) = (x * self.size.0 as f32, y * self.size.1 as f32);
        match (self.tabs.first(), self.tabs.last()) {
            (Some(first), Some(last)) => px >= first.0 && px < first.2 && py >= first.1 && py < last.3,
            _ => false,
        }
    }

    pub fn at_share(&self, x: f32, y: f32) -> Option<Hit> {
        self.at(x * self.size.0 as f32, y * self.size.1 as f32)
    }
}

/// A text of the language catalogs.
fn t(key: &str) -> &str {
    victyx_core::i18n::text(key)
}

/// The grounds, darkest first.
const VEIL: Rgb = (0x12, 0x0D, 0x1A);
const RAIL: Rgb = (0x15, 0x0F, 0x22);
const CARD: Rgb = (0x21, 0x17, 0x33);
const CARD_LINE: Rgb = (0x2A, 0x1E, 0x42);
const PICKED: Rgb = (0x36, 0x28, 0x4F);
const TRACK: Rgb = (0x4A, 0x38, 0x70);
const KEY_LINE: Rgb = (0x5A, 0x45, 0x85);
/// The inks.
const BRIGHT: Rgb = (0xFF, 0xFF, 0xFF);
const INK: Rgb = (0xF3, 0xED, 0xFB);
const SOFT: Rgb = (0xB7, 0xA9, 0xD1);
const MUTED: Rgb = (0xA8, 0x98, 0xC2);
const FAINT: Rgb = (0x7A, 0x6C, 0x93);
const WARN: Rgb = (0xFF, 0xB0, 0x67);
/// The gradient's stops: violet, magenta at 55%, orange.
const VIOLET: Rgb = (0x8B, 0x45, 0xFF);
const MAGENTA: Rgb = (0xD4, 0x40, 0x9C);
const ORANGE: Rgb = (0xFF, 0x8A, 0x3C);

const HEAD: &str = "Bahnschrift SemiBold";
const BODY: &str = "Segoe UI";
const STRONG: &str = "Segoe UI Semibold";

/// The gradient's colour `at` of its way (0 violet, 1 orange).
pub fn gradient(at: f32) -> Rgb {
    let at = at.clamp(0.0, 1.0);
    if at < 0.55 { mix_rgb(VIOLET, MAGENTA, at / 0.55) } else { mix_rgb(MAGENTA, ORANGE, (at - 0.55) / 0.45) }
}

/// How far a point is outside a HUD plate: the box with its top-left and bottom-right corners
/// cut at 45 degrees by `r` (at most half the shorter side); negative inside. Every card, rim,
/// track and key of the menu is one, as the panels' (`crate::kit`).
fn round_box(px: f32, py: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
    let c = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (qx, qy) = ((px - cx).abs() - (x1 - x0) / 2.0, (py - cy).abs() - (y1 - y0) / 2.0);
    let edge = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0);
    let cut_tl = (c - ((px - x0) + (py - y0))) * std::f32::consts::FRAC_1_SQRT_2;
    let cut_br = (c - ((x1 - px) + (y1 - py))) * std::f32::consts::FRAC_1_SQRT_2;
    edge.max(cut_tl).max(cut_br)
}

/// The pixels of a round box that lie `deep` or more inside its edge, as columns and rows
/// (both ends counted; empty when the first is past the last): there the distance needs no
/// working out. Most of a card's pixels, and all a rim skips.
fn inner((x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, deep: f32) -> (i32, i32, i32, i32) {
    let (hw, hh) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    // (Far enough in that the cut corners are not near either.)
    let m = (r.min(hw).min(hh).max(0.0).max(deep) * 1.75).min(hw).min(hh);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    (
        (cx - (hw - m) - 0.5).ceil() as i32,
        (cx + (hw - m) - 0.5).floor() as i32,
        (cy - (hh - m) - 0.5).ceil() as i32,
        (cy + (hh - m) - 0.5).floor() as i32,
    )
}

/// What a filled shape is coloured by.
#[derive(Clone, Copy)]
enum Fill {
    Flat(Rgb),
    /// The gradient from left to right of the shape's box.
    Across,
    /// The gradient from the top to the bottom of the shape's box.
    Down,
}

/// The drawing this look needs beyond the canvas's own.
struct Pen<'a> {
    c: &'a mut Canvas,
    geo: Geo,
}

impl Pen<'_> {
    /// A box with round corners, filled; `a` how solid.
    fn card(&mut self, b: (f32, f32, f32, f32), r: f32, fill: Fill, a: f32) {
        let (w, h) = (self.c.w, self.c.h);
        let (x0, y0, x1, y1) = b;
        let px = self.c.px();
        let (ia, ib, ja, jb) = inner(b, r, 0.5);
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let whole = x >= ia && x <= ib && y >= ja && y <= jb;
                let cover = if whole { 1.0 } else { (0.5 - round_box(fx, fy, b, r)).clamp(0.0, 1.0) };
                if cover > 0.0 {
                    let rgb = match fill {
                        Fill::Flat(rgb) => rgb,
                        Fill::Across => gradient((fx - x0) / (x1 - x0).max(1.0)),
                        Fill::Down => gradient((fy - y0) / (y1 - y0).max(1.0)),
                    };
                    Canvas::put(px, w, h, x, y, rgb, a * cover, true);
                }
            }
        }
    }

    /// The line around a box with round corners, `t` thick, inside its edge.
    fn rim(&mut self, b: (f32, f32, f32, f32), r: f32, t: f32, fill: Fill, a: f32) {
        let (w, h) = (self.c.w, self.c.h);
        let (x0, y0, x1, y1) = b;
        let px = self.c.px();
        let (ia, ib, ja, jb) = inner(b, r, t + 1.0);
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            let mut x = (x0.floor() as i32 - 1).max(0);
            let end = (x1.ceil() as i32 + 1).min(w);
            while x < end {
                // Past the line's inside: nothing of it until the far side.
                if y >= ja && y <= jb && x >= ia && x <= ib {
                    x = ib + 1;
                    continue;
                }
                let at = x;
                x += 1;
                let x = at;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = round_box(fx, fy, b, r);
                let cover = (0.5 - (d + t / 2.0).abs() + t / 2.0).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let rgb = match fill {
                        Fill::Flat(rgb) => rgb,
                        Fill::Across => gradient((fx - x0) / (x1 - x0).max(1.0)),
                        Fill::Down => gradient((fy - y0) / (y1 - y0).max(1.0)),
                    };
                    Canvas::put(px, w, h, x, y, rgb, a * cover, true);
                }
            }
        }
    }

    fn font(&self, face: &'static str, px: f32, weight: i32) -> Font {
        (face, self.geo.px(px), weight)
    }

    /// Text at `x` with its middle at `mid`. (The top is placed by Bahnschrift's measures;
    /// Segoe UI's letters sit a little higher in their line.)
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let lift = if font.0 == HEAD { 0.0 } else { font.1 as f32 * 0.10 };
        self.c.text_at(x, mid - lift - font.1 as f32 * 0.62, text, font, rgb);
    }

    fn text_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.c.width(text, font);
        self.text(right - w, mid, text, font, rgb);
    }

    fn text_mid(&mut self, centre: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.c.width(text, font);
        self.text(centre - w / 2.0, mid, text, font, rgb);
    }

    /// A bar of the gradient across `b`, its top leaning right by `lean`.
    fn slant(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), lean: f32) {
        let (w, h) = (self.c.w, self.c.h);
        let px = self.c.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let fy = y as f32 + 0.5;
            let shift = lean * (y1 - fy) / (y1 - y0).max(1.0);
            let cover_y = (fy - y0 + 0.5).clamp(0.0, 1.0).min((y1 - fy + 0.5).clamp(0.0, 1.0));
            let (a, b) = (x0 + shift, x1 + shift);
            for x in (a.floor() as i32).max(0)..(b.ceil() as i32 + 1).min(w) {
                let fx = x as f32 + 0.5;
                let cover = (fx - a + 0.5).clamp(0.0, 1.0).min((b - fx + 0.5).clamp(0.0, 1.0)) * cover_y;
                if cover > 0.0 {
                    Canvas::put(px, w, h, x, y, gradient((fx - x0) / (x1 - x0).max(1.0)), cover, true);
                }
            }
        }
    }

    /// `text` with each letter the gradient's colour at its place. Where it ends.
    fn text_gradient(&mut self, x: f32, mid: f32, text: &str, font: Font) -> f32 {
        let whole = self.c.width(text, font).max(1.0);
        let mut at = x;
        let mut buf = [0u8; 4];
        for ch in text.chars() {
            let one = ch.encode_utf8(&mut buf);
            let w = self.c.width(one, font);
            self.text(at, mid, one, font, gradient((at - x + w / 2.0) / whole));
            at += w;
        }
        at
    }

    /// A key's cap with its name, ending at `right`. Its width.
    fn key(&mut self, right: f32, mid: f32, name: &str) -> f32 {
        let g = self.geo;
        let font = self.font(STRONG, 19.0, 600);
        let wide = (self.c.width(name, font) + g.s(22.0) * g.text).max(g.s(40.0) * g.text);
        let half = g.s(17.0) * g.text;
        let b = (right - wide, mid - half, right, mid + half);
        self.card(b, g.s(8.0), Fill::Flat(CARD), 1.0);
        self.rim(b, g.s(8.0), g.s(1.6).max(1.0), Fill::Flat(KEY_LINE), 1.0);
        self.text_mid(right - wide / 2.0, mid, name, font, INK);
        wide
    }

    /// A button of the foot: its key, then its word at the key's left. Where it begins.
    fn foot_button(&mut self, right: f32, mid: f32, word: &str, key: char, pad: bool) -> f32 {
        let g = self.geo;
        let name = match (key, pad) {
            ('T', true) => "LB / RB",
            ('T', false) => "Q / E",
            ('A', true) => "A",
            ('B', true) => "B",
            ('X', true) => "X",
            ('Y', true) => "Y",
            ('A', false) => "Enter",
            ('X', false) => "Space",
            ('Y', false) => "F",
            _ => "Esc",
        };
        let wide = self.key(right, mid, name);
        let font = self.font(BODY, 22.0, 400);
        let end = right - wide - g.s(12.0) * g.text;
        let x = end - self.c.width(word, font);
        self.text(x, mid, word, font, SOFT);
        x
    }
}

/// A row's control against the right of its card (`right`), its middle at `mid`.
#[allow(clippy::too_many_arguments)]
fn control(p: &mut Pen, control: Control, value: &str, many: bool, mid: f32, right: f32, label_end: f32, picked: bool, dim: bool) -> Option<(f32, f32)> {
    let g = p.geo;
    let ink = if dim { FAINT } else if picked { BRIGHT } else { INK };
    let font = p.font(if picked { STRONG } else { BODY }, 23.0, if picked { 600 } else { 400 });
    match control {
        Control::Switch(on) => {
            let (wd, ht) = (g.s(56.0), g.s(28.0));
            let b = (right - wd, mid - ht / 2.0, right, mid + ht / 2.0);
            // The track and its knob are plates with the same cut (less the gap's share on the
            // diagonal), the knob a little wider than tall, so the gap is even all round.
            let (cut, gap) = (ht * 0.32, g.s(3.5));
            p.card(b, cut, if on { Fill::Across } else { Fill::Flat(TRACK) }, 1.0);
            let kw = ht * 0.95;
            let kx0 = if on { right - gap - kw } else { right - wd + gap };
            p.card((kx0, mid - ht / 2.0 + gap, kx0 + kw, mid + ht / 2.0 - gap), cut - gap * 0.586, Fill::Flat(if on { BRIGHT } else { SOFT }), 1.0);
            let word = if on { t("menu.choice.on") } else { t("menu.choice.off") };
            p.text_right(right - wd - g.s(16.0), mid, word, font, if on { ink } else if dim { FAINT } else { MUTED });
            None
        }
        Control::Choice => {
            // The value between its two arrows; the arrows only on the row picked, where
            // left and right turn it.
            let arrows = picked && many;
            let end = if arrows { right - g.s(26.0) } else { right };
            let room = (end - label_end - g.s(if arrows { 70.0 } else { 36.0 })).max(g.s(160.0));
            let shown = p.c.fitted(value, font, room);
            let wide = p.c.width(&shown, font);
            p.text(end - wide, mid, &shown, font, ink);
            if arrows {
                let tall = g.s(15.0);
                p.c.chevron(right - g.s(7.0), mid, tall, true, ORANGE);
                p.c.chevron(end - wide - g.s(19.0), mid, tall, false, VIOLET);
            }
            // Where the arrow back and the arrow on are.
            arrows.then(|| (end - wide - g.s(19.0), right - g.s(7.0)))
        }
    }
}

/// A name the menu gives in capitals, as VIctyx writes names: its first letter a capital, the
/// rest small ("WATER AND VOLUMETRICS" is "Water and volumetrics"); a first word of two or
/// three letters is a short form and stays ("HUD and stats"). A name with a small letter in it
/// is the menu's own writing and stays, and so does one of three letters at most.
fn soft(name: &str) -> String {
    if name.chars().any(char::is_lowercase) || name.chars().filter(|c| c.is_alphabetic()).count() <= 3 {
        return name.to_owned();
    }
    let mut out = String::with_capacity(name.len());
    for (n, word) in name.split(' ').enumerate() {
        if n > 0 {
            out.push(' ');
        }
        if n > 0 {
            out.extend(word.chars().flat_map(char::to_lowercase));
        } else if (2..=3).contains(&word.chars().count()) {
            out.push_str(word);
        } else {
            let mut letters = word.chars();
            if let Some(c) = letters.next() {
                out.extend(c.to_uppercase());
                out.extend(letters.flat_map(char::to_lowercase));
            }
        }
    }
    out
}

/// The menu's share of the output's 16:9 area, each way.
const SHARE: f32 = 0.72;
/// Output pixels to a reference one under which the letters are too small to read: on a small
/// output the menu takes a larger share instead.
const LEAST: f32 = 0.5;
/// The cut of the menu's two corners, in reference units.
const CUT: f32 = 34.0;

/// The menu's size on an output `w` x `h`.
fn window(w: u32, h: u32) -> (u32, u32) {
    let whole = (w as f32 / 1920.0).min(h as f32 / 1080.0);
    let k = (whole * SHARE).max(LEAST).min(whole * 0.96);
    (((1920.0 * k).round() as u32).min(w), ((1080.0 * k).round() as u32).min(h))
}

/// The picture of `v` for an output `w` x `h`, to be shown in its middle: its own size, and its
/// pixels.
pub fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    paint_with_places(v, w, h).map(|(picture, _)| picture)
}

/// As [`paint`], with where its parts are on the output, for the mouse.
#[allow(clippy::type_complexity)]
pub fn paint_with_places(v: &View, w: u32, h: u32) -> Option<((u32, u32, Vec<[u8; 4]>), Places)> {
    if w < 64 || h < 36 {
        return None;
    }
    let output = (w, h);
    let (w, h) = window(w, h);
    let mut places = Places { size: output, ..Places::default() };
    let mut canvas = Canvas::new(w, h, v.chinese)?;
    let geo = Geo::of(w, h, v.text);
    // The menu's ground: one dark violet, as see-through as the menu is set.
    {
        let alpha = (255.0 * (1.0 - f32::from(v.see) / 100.0)).round() as u8;
        for p in canvas.px().chunks_exact_mut(4) {
            p.copy_from_slice(&[VEIL.2, VEIL.1, VEIL.0, alpha]);
        }
    }
    let mut p = Pen { c: &mut canvas, geo };
    let g = geo;
    let hair = g.s(1.5).max(1.0);
    let (fw, fh) = (w as f32, h as f32);

    // ---- The rail: the name, then every tab.
    let rail = g.x(372.0);
    p.c.rect(0.0, 0.0, rail, fh, RAIL, 0.86, true);
    p.c.rect(rail - hair, 0.0, rail, fh, CARD_LINE, 1.0, true);
    // The name: leaning, VI in the gradient, ctyx white, a slanted gradient bar under it.
    let name_font = p.font(HEAD, 52.0, 700 | ITALIC);
    let vi = p.c.width("VI", name_font);
    let word = vi + p.c.width("ctyx", name_font);
    let (nx, nmid) = (g.x(30.0), g.y(58.0));
    p.text_gradient(nx, nmid, "VI", name_font);
    p.text(nx + vi, nmid, "ctyx", name_font, BRIGHT);
    let (u0, u1, lean) = (g.y(90.0), g.y(96.0), g.s(6.0));
    p.slant((nx - g.s(4.0), u0, nx + word * 0.85, u1), lean);
    let caption = p.font(BODY, 20.0, 400);
    // (VIctyx's own caption: the word alone, not the base's name before it.)
    p.text(g.x(30.0), g.y(122.0), t("menu.title"), caption, MUTED);
    let tab_font = p.font(BODY, 24.0, 400);
    let tab_strong = p.font(STRONG, 24.0, 600);
    let step = (56.0f32).min(760.0 / v.tabs.len().max(1) as f32);
    for (i, name) in v.tabs.iter().enumerate() {
        let y0 = 160.0 + step * i as f32;
        let (b, mid) = ((g.x(24.0), g.y(y0), g.x(348.0), g.y(y0 + step - 6.0)), g.y(y0 + (step - 6.0) / 2.0));
        let active = i == v.tab;
        places.tabs.push(b);
        if active {
            p.card(b, g.s(10.0), Fill::Flat(PICKED), 1.0);
            p.card((b.0 + g.s(8.0), b.1 + g.s(10.0), b.0 + g.s(13.0), b.3 - g.s(10.0)), g.s(3.0), Fill::Down, 1.0);
        }
        let font = if active { tab_strong } else { tab_font };
        let shown = p.c.fitted(&soft(name), font, g.s(280.0));
        p.text(g.x(52.0), mid, &shown, font, if active { BRIGHT } else { MUTED });
        // A tab with a setting off its default: a dot at the rail's edge.
        if v.tabs_changed.get(i) == Some(&true) {
            p.c.disc(g.x(330.0), mid, g.s(3.5), if active { ORANGE } else { VIOLET });
        }
    }

    // ---- The tab's rows.
    let (lx0, lx1): (f32, f32) = (412.0, 1180.0);
    let (top, bottom): (f32, f32) = (140.0, 962.0);
    let title_font = p.font(HEAD, 44.0, 600);
    p.text(g.x(lx0), g.y(68.0), &soft(v.tabs.get(v.tab).map_or("", String::as_str)), title_font, BRIGHT);
    p.c.rect(g.x(lx0), g.y(116.0), g.x(1880.0), g.y(116.0) + hair, CARD_LINE, 1.0, true);
    let (row_h, head_h, head_gap) = (60.0f32, 46.0f32, 16.0f32);
    let mut ys: Vec<(f32, f32)> = Vec::with_capacity(v.lines.len());
    let mut y = top;
    for (i, l) in v.lines.iter().enumerate() {
        let tall = if matches!(l, Line::Heading(_)) {
            if i > 0 {
                y += head_gap;
            }
            head_h
        } else {
            row_h
        };
        ys.push((y, y + tall));
        y += tall;
    }
    let content_end = y;
    let scroll = kept_scroll(v.tab, &v.lines, &ys, v.picked, top, bottom);
    let section_font = p.font(STRONG, 19.0, 600);
    let mut counter = (0, 0);
    for (i, (l, &(y0, y1))) in v.lines.iter().zip(&ys).enumerate() {
        if matches!(l, Line::Row { .. }) {
            counter.1 += 1;
            if i == v.picked {
                counter.0 = counter.1;
            }
        }
        let (y0, y1) = (y0 - scroll, y1 - scroll);
        if y0 < top - 0.5 || y1 > bottom + 0.5 {
            continue;
        }
        // A heading is not left at the foot without its first row.
        if matches!(l, Line::Heading(_)) && ys.get(i + 1).is_some_and(|&(_, next)| next - scroll > bottom + 0.5) {
            continue;
        }
        match l {
            Line::Heading(title) => {
                let mid = g.y(y1 - 18.0);
                p.text(g.x(lx0 + 6.0), mid, title, section_font, MUTED);
                let after = g.x(lx0 + 6.0) + p.c.width(title, section_font) + g.s(16.0);
                p.c.rect(after, mid, g.x(lx1), mid + hair, CARD_LINE, 1.0, true);
            }
            Line::Row { label, value, values, control: kind, dim, pending } => {
                let picked = i == v.picked;
                let b = (g.x(lx0), g.y(y0 + 3.0), g.x(lx1), g.y(y1 - 3.0));
                let mid = (b.1 + b.3) / 2.0;
                // The row picked on a ground of its own; the others on the menu's, apart by room
                // and a hair under each.
                if picked {
                    p.card(b, g.s(10.0), Fill::Flat(PICKED), 1.0);
                    p.rim(b, g.s(10.0), g.s(2.0).max(1.2), Fill::Across, 1.0);
                } else {
                    p.c.rect(b.0 + g.s(12.0), b.3 + g.s(2.5) - hair / 2.0, b.2 - g.s(12.0), b.3 + g.s(2.5) + hair / 2.0, CARD_LINE, 0.7, true);
                }
                // A value off its default: a short bar of the gradient at the row's left.
                if v.changed.get(i) == Some(&true) {
                    p.card((b.0 + g.s(9.0), b.1 + g.s(15.0), b.0 + g.s(13.0), b.3 - g.s(15.0)), g.s(2.0), Fill::Down, 1.0);
                }
                let font = p.font(if picked { STRONG } else { BODY }, 24.0, if picked { 600 } else { 400 });
                let shown = p.c.fitted(label, font, g.s(470.0));
                let ink = if *dim { FAINT } else if picked { BRIGHT } else { INK };
                p.text(g.x(lx0 + 24.0), mid, &shown, font, ink);
                let mut label_end = g.x(lx0 + 24.0) + p.c.width(&shown, font);
                if *pending {
                    // Changed, and waiting for the next start.
                    p.c.disc(label_end + g.s(14.0), mid, g.s(4.5), ORANGE);
                    label_end += g.s(24.0);
                }
                places.rows.push((counter.1 - 1, b));
                if let Some((back, on)) = control(&mut p, *kind, value, values.len() > 1, mid, g.x(lx1 - 24.0), label_end, picked, *dim) {
                    let reach = g.s(20.0);
                    places.arrows = Some(((back - reach, b.1, back + reach, b.3), (on - reach, b.1, on + reach, b.3)));
                }
            }
        }
    }
    // Where the row picked is among the tab's, level with the tab's name.
    if counter.0 > 0 {
        let cf = p.font(BODY, 22.0, 400);
        let rest = format!(" / {}", counter.1);
        let rw = p.c.width(&rest, cf);
        p.text(g.x(lx1) - rw, g.y(74.0), &rest, cf, FAINT);
        p.text_right(g.x(lx1) - rw, g.y(74.0), &counter.0.to_string(), cf, INK);
    }
    // More above or below: a bar at the list's right, as long as the part shown.
    let total = content_end - top;
    if total > bottom - top + 0.5 {
        let (bx0, bx1) = (g.x(lx1 + 10.0), g.x(lx1 + 16.0));
        p.card((bx0, g.y(top + 3.0), bx1, g.y(bottom - 3.0)), g.s(3.0), Fill::Flat(CARD), 0.8);
        let t0 = top + (bottom - top) * (scroll / total);
        let t1 = (t0 + (bottom - top) * ((bottom - top) / total)).min(bottom);
        p.card((bx0, g.y(t0 + 3.0), bx1, g.y(t1 - 3.0)), g.s(3.0), Fill::Down, 1.0);
    }

    // ---- What the row picked does.
    let help = (g.x(1220.0), g.y(top + 3.0), g.x(1880.0), g.y(bottom - 3.0));
    p.card(help, g.s(14.0), Fill::Flat(RAIL), 0.9);
    p.rim(help, g.s(14.0), hair, Fill::Flat(CARD_LINE), 1.0);
    // The HUD trim: the gradient along the top after the cut, and a short piece before the
    // bottom cut.
    let (cut, trim) = (g.s(14.0), g.s(4.0).max(1.5));
    p.card((help.0 + cut, help.1, help.0 + (help.2 - help.0) * 0.42, help.1 + trim), 0.0, Fill::Across, 1.0);
    p.card((help.2 - cut - g.s(110.0), help.3 - trim, help.2 - cut, help.3), 0.0, Fill::Across, 1.0);
    let (hx0, hx1): (f32, f32) = (1252.0, 1848.0);
    let help_title = p.font(HEAD, 34.0, 600);
    let help_font = p.font(BODY, 23.0, 400);
    let help_strong = p.font(STRONG, 23.0, 600);
    let shown = p.c.fitted(&soft(&v.help_title), help_title, g.s(hx1 - hx0));
    p.text(g.x(hx0), g.y(top + 48.0), &shown, help_title, BRIGHT);
    let mut hy = top + 122.0;
    let line = 35.0;
    let foot = bottom - 30.0;
    for l in p.c.wrap(&v.help_text, help_font, g.s(hx1 - hx0)) {
        if hy > foot {
            break;
        }
        p.text(g.x(hx0), g.y(hy), &l, help_font, INK);
        hy += line;
    }
    if v.options.len() > 1 {
        hy += 22.0;
        p.text(g.x(hx0), g.y(hy), &v.words.options, section_font, MUTED);
        hy += 40.0;
        for (n, (o, current)) in v.options.iter().enumerate() {
            if hy > foot {
                break;
            }
            let b = (g.x(hx0 - 10.0), g.y(hy - 19.0), g.x(hx1 + 10.0), g.y(hy + 19.0));
            places.options.push(b);
            if v.choosing == Some(n) {
                p.card(b, g.s(8.0), Fill::Flat(PICKED), 1.0);
                p.rim(b, g.s(8.0), g.s(1.6).max(1.0), Fill::Across, 1.0);
            }
            if *current {
                p.card((g.x(hx0 + 2.0), g.y(hy - 6.0), g.x(hx0 + 14.0), g.y(hy + 6.0)), g.s(6.0), Fill::Across, 1.0);
            } else {
                p.c.ring(g.x(hx0 + 8.0), g.y(hy), g.s(5.0), g.s(1.5).max(1.0), KEY_LINE);
            }
            let shown = p.c.fitted(o, help_font, g.s(hx1 - hx0 - 34.0));
            p.text(g.x(hx0 + 30.0), g.y(hy), &shown, if *current { help_strong } else { help_font }, if *current { BRIGHT } else { SOFT });
            hy += 38.0;
        }
    }
    if !v.notes.is_empty() {
        hy += 20.0;
        for note in &v.notes {
            // A line after a tab: plain help under the warning.
            let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
            for (part, ink, f) in [(warn, WARN, help_strong), (plain, INK, help_font)] {
                for l in p.c.wrap(part, f, g.s(hx1 - hx0)) {
                    if hy > foot {
                        break;
                    }
                    p.text(g.x(hx0), g.y(hy), &l, f, ink);
                    hy += line;
                }
            }
        }
    }

    // ---- The foot: what the menu says, and the keys.
    let foot_mid = g.y(1024.0);
    let mut right = g.x(1880.0);
    for (word, key) in v.words.buttons.iter().rev() {
        let end = right;
        right = p.foot_button(right, foot_mid, word, *key, v.pad);
        places.buttons.push((*key, (right, foot_mid - g.s(24.0), end, foot_mid + g.s(24.0))));
        right -= g.s(30.0);
    }
    if let Some(note) = &v.foot_note {
        let f = p.font(BODY, 22.0, 400);
        let room = (right - g.x(lx0) - g.s(40.0)).max(g.s(200.0));
        let note = p.c.fitted(note, f, room);
        p.c.disc(g.x(lx0 + 8.0), foot_mid, g.s(4.5), ORANGE);
        p.text(g.x(lx0 + 24.0), foot_mid, &note, f, WARN);
    }

    // ---- Reset the tab? A card over all of it.
    if v.ask_reset {
        p.c.rect(0.0, 0.0, fw, fh, VEIL, 0.82, true);
        let b = (g.x(560.0), g.y(330.0), g.x(1360.0), g.y(750.0));
        p.card(b, g.s(18.0), Fill::Flat(CARD), 1.0);
        p.rim(b, g.s(18.0), g.s(2.0).max(1.2), Fill::Across, 1.0);
        let big = p.font(HEAD, 48.0, 600);
        let mut yy = 410.0;
        for l in p.c.wrap(&v.words.reset_title, big, g.s(700.0)) {
            p.text(g.x(610.0), g.y(yy), &l, big, BRIGHT);
            yy += 56.0;
        }
        let mut ty = yy + 36.0;
        for l in p.c.wrap(&v.words.reset_text, help_font, g.s(700.0)) {
            if ty > 650.0 {
                break;
            }
            p.text(g.x(610.0), g.y(ty), &l, help_font, INK);
            ty += line;
        }
        let mid = g.y(700.0);
        let tall = g.s(26.0);
        let no_end = g.x(1310.0);
        let no_from = p.foot_button(no_end, mid, &v.words.no, 'B', v.pad);
        let yes_end = no_from - g.s(30.0);
        let yes_from = p.foot_button(yes_end, mid, &v.words.yes, 'A', v.pad);
        places.asked = Some(((yes_from, mid - tall, yes_end, mid + tall), (no_from, mid - tall, no_end, mid + tall)));
    }

    // ---- The plate's edge: a line round it, the gradient along the top after the cut and a
    // short piece before the bottom cut, as the panels' (`crate::kit::ground`).
    let (plate, cut, trim) = ((0.0, 0.0, fw, fh), g.s(CUT), g.s(5.0).max(2.0));
    p.rim(plate, cut, g.s(2.0).max(1.2), Fill::Flat(KEY_LINE), 1.0);
    p.card((cut, 0.0, fw * 0.42, trim), 0.0, Fill::Across, 1.0);
    p.card((fw - cut - g.s(160.0), fh - trim, fw - cut, fh), 0.0, Fill::Across, 1.0);
    let mut px = canvas.finish();
    clear_outside(&mut px, w, plate, cut);
    places.move_by(((output.0 - w) / 2) as f32, ((output.1 - h) / 2) as f32);
    Some(((w, h, px), places))
}

/// Clears the pixels of a picture `w` wide that are outside the plate `b`, its edge smoothed.
fn clear_outside(px: &mut [[u8; 4]], w: u32, b: Rect, cut: f32) {
    let (ia, ib, ja, jb) = inner(b, cut, 0.5);
    for (y, row) in px.chunks_exact_mut(w as usize).enumerate() {
        let deep = (ja..=jb).contains(&(y as i32));
        for (x, p) in row.iter_mut().enumerate() {
            if deep && (ia..=ib).contains(&(x as i32)) {
                continue;
            }
            let cover = (0.5 - round_box(x as f32 + 0.5, y as f32 + 0.5, b, cut)).clamp(0.0, 1.0);
            p[3] = (f32::from(p[3]) * cover).round() as u8;
        }
    }
}


/// The list's scroll for tab `tab`, rows at `ys` (top, bottom) with `picked` highlighted: the
/// tab's last scroll, moved only as far as keeps the picked row (and a heading just above it)
/// between `top` and `bottom`. Kept by tab, so moving up from the bottom moves the highlight
/// inside the list instead of the list under it, and a tab comes back as it was left (after
/// larpcity/larp's own list layout, which this painter does not use).
pub fn kept_scroll(tab: usize, lines: &[Line], ys: &[(f32, f32)], picked: usize, top: f32, bottom: f32) -> f32 {
    static KEPT: std::sync::Mutex<Vec<f32>> = std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() <= tab {
        kept.resize(tab + 1, 0.0);
    }
    let scroll = scroll_from(kept[tab], lines, ys, picked, top, bottom);
    kept[tab] = scroll;
    scroll
}

/// [`kept_scroll`] from a given last scroll, nothing kept.
pub fn scroll_from(previous: f32, lines: &[Line], ys: &[(f32, f32)], picked: usize, top: f32, bottom: f32) -> f32 {
    let content_end = ys.last().map_or(top, |&(_, end)| end);
    let mut scroll = previous.clamp(0.0, (content_end - bottom).max(0.0));
    if let Some(&(start, end)) = ys.get(picked) {
        let start = if picked > 0 && matches!(lines.get(picked - 1), Some(Line::Heading(_))) { ys[picked - 1].0 } else { start };
        if end - scroll > bottom {
            scroll = end - bottom;
        }
        if start - scroll < top {
            scroll = start - top;
        }
    }
    scroll.clamp(0.0, (content_end - bottom).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_on_what_was_drawn_there() {
        let places = Places {
            size: (1000, 500),
            tabs: vec![(10.0, 100.0, 200.0, 140.0), (10.0, 150.0, 200.0, 190.0)],
            rows: vec![(3, (300.0, 100.0, 700.0, 150.0)), (4, (300.0, 160.0, 700.0, 210.0))],
            arrows: Some(((560.0, 160.0, 600.0, 210.0), (660.0, 160.0, 700.0, 210.0))),
            options: vec![(750.0, 300.0, 990.0, 330.0)],
            buttons: vec![('B', (900.0, 460.0, 990.0, 490.0))],
            asked: None,
        };
        assert_eq!(places.at(50.0, 160.0), Some(Hit::Tab(1)));
        assert_eq!(places.at(400.0, 120.0), Some(Hit::Row(3)));
        // In the picked row: its arrows before the row itself.
        assert_eq!(places.at(400.0, 180.0), Some(Hit::Row(4)));
        assert_eq!(places.at(580.0, 180.0), Some(Hit::Back));
        assert_eq!(places.at(680.0, 180.0), Some(Hit::On));
        assert_eq!(places.at(800.0, 310.0), Some(Hit::Option(0)));
        assert_eq!(places.at(950.0, 470.0), Some(Hit::Button('B')));
        assert_eq!(places.at(250.0, 250.0), None);
        // By shares of the picture.
        assert_eq!(places.at_share(0.05, 0.32), Some(Hit::Tab(1)));
        // While the reset is asked: yes, no, and nothing else.
        let asked = Places { asked: Some(((400.0, 300.0, 480.0, 340.0), (500.0, 300.0, 580.0, 340.0))), ..places };
        assert_eq!(asked.at(440.0, 320.0), Some(Hit::Yes));
        assert_eq!(asked.at(540.0, 320.0), Some(Hit::No));
        assert_eq!(asked.at(50.0, 160.0), None);
    }

    #[test]
    fn the_menu_floats_and_stays_readable() {
        assert_eq!(window(2560, 1440), (1843, 1037));
        assert_eq!(window(3840, 2160), (2765, 1555));
        // Ultrawide: as large as on 16:9 of the same height.
        assert_eq!(window(3440, 1440), (1843, 1037));
        // Small outputs: larger shares, never past the output.
        assert_eq!(window(1280, 720), (960, 540));
        let (w, h) = window(640, 360);
        assert!(w < 640 && h < 360 && w > 600);
    }

    #[test]
    fn outside_the_plate_is_clear() {
        let mut px = vec![[9, 9, 9, 200u8]; 200 * 100];
        clear_outside(&mut px, 200, (0.0, 0.0, 200.0, 100.0), 20.0);
        let a = |x: usize, y: usize| px[y * 200 + x][3];
        assert_eq!((a(0, 0), a(199, 99)), (0, 0));
        assert_eq!((a(199, 0), a(0, 99), a(100, 50), a(30, 5)), (200, 200, 200, 200));
    }

    #[test]
    fn names_in_capitals_are_softened() {
        assert_eq!(soft("WATER AND VOLUMETRICS"), "Water and volumetrics");
        assert_eq!(soft("HUD AND STATS"), "HUD and stats");
        assert_eq!(soft("HUD"), "HUD");
        assert_eq!(soft("Render size"), "Render size");
        assert_eq!(soft("DISPLAY"), "Display");
    }

    #[test]
    fn the_gradient_runs_violet_to_orange_through_magenta() {
        assert_eq!(gradient(0.0), VIOLET);
        assert_eq!(gradient(0.55), MAGENTA);
        assert_eq!(gradient(1.0), ORANGE);
        assert_eq!(gradient(-3.0), VIOLET);
        assert_eq!(gradient(7.0), ORANGE);
    }

    #[test]
    fn a_plate_is_negative_inside_and_grows_outside() {
        let b = (10.0, 10.0, 110.0, 60.0);
        assert!(round_box(60.0, 35.0, b, 8.0) < 0.0);
        // On the middle of a side: at the edge.
        assert!(round_box(60.0, 10.0, b, 8.0).abs() < 1e-4);
        // The top-left corner is cut away.
        assert!(round_box(10.5, 10.5, b, 8.0) > 0.0);
        assert!((round_box(120.0, 35.0, b, 8.0) - 10.0).abs() < 1e-4);
        // A cut larger than the box holds is half its height.
        assert!(round_box(10.5, 35.0, b, 400.0) < 0.0);
    }
    #[test]
    fn the_rail_is_from_the_first_tab_to_the_last_gaps_and_all() {
        let places = Places { size: (1000, 500), tabs: vec![(10.0, 100.0, 200.0, 140.0), (10.0, 150.0, 200.0, 190.0)], ..Places::default() };
        assert!(places.over_rail(0.1, 0.25)); // on the first tab
        assert!(places.over_rail(0.1, 0.29)); // in the gap between the two
        assert!(!places.over_rail(0.1, 0.1)); // over them
        assert!(!places.over_rail(0.5, 0.25)); // beside them
        assert!(!Places::default().over_rail(0.0, 0.0));
    }
}
