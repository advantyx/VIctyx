//! Panels of text the layer draws over the frame it presents: the settings
//! menu (`victyx_hle::settings`) in the middle, the performance panel
//! ([`perf`]) in the top left corner, and the pipelines' progress
//! (`crate::pipeline`) in the middle of the top, each shown and hidden on
//! its own.
//! Drawn on the host side, at the output size, after the title's frame is
//! copied into the swap chain's buffer.
//!
//! A panel is opaque. It is drawn into pixels on the processor once per
//! change of its content, into an upload buffer of its own, and each
//! present while it shows copies that buffer into the back buffer
//! (`CopyTextureRegion`), on either path a picture reaches the swap chain
//! by (`Host::present`, and frame generation's own presents). With none
//! shown, the present reads one flag and nothing else is done; nothing runs
//! on the recording threads.

mod font;
pub mod perf;
mod painted;
pub mod panels;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (the performance panel's memory pools).
    Rgb([u8; 3]),
}

/// What a row is, which sets its height and its background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
    /// A thin row with a line across.
    Rule,
    /// A bar graph across the row, oldest bar first, the newest against
    /// the right margin: each bar's height (255 the row's) and colour.
    /// Its spans are not drawn.
    Bars(Vec<(u8, Tone)>),
    /// A row of two lines' height whose first span is drawn at twice the
    /// size (each of its characters takes two columns); the other spans
    /// stand on its baseline.
    Head,
    /// A thin bar across the row, `thick` pixels high before scaling, a
    /// pixel below the row's top: a dim track, the parts laid on it from
    /// the left (each's length in 65,535ths of the track, and its colour),
    /// and a light mark across the row's height at `mark` (the same
    /// scale). The row is three pixels higher than the bar. Its spans are
    /// not drawn.
    Meter { parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8 },
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// The columns kept clear between a row's left text and a value held
/// against its right edge, by [`Panel::fit`].
const FIT_GAP: u16 = 2;

impl Panel {
    /// Widens the panel to what its rows need, at least `least` columns, and
    /// moves every span held against the right edge (its last column the
    /// edge's) out with it. A row needs a span that ends past the edge, and
    /// a value at the edge [`FIT_GAP`] columns clear of the text before it.
    /// The panels lay their values against a width their English labels fit
    /// in; translated labels run longer ("não nomeada por nenhum pool" is 27
    /// columns of a 30-column panel), and a fixed width drew them under their
    /// values. A head row's first span takes two columns a character.
    pub fn fit(mut self, least: u16) -> Self {
        let edge = self.columns;
        let width = |row: &Row, i: usize| {
            let big = if row.band == Band::Head && i == 0 { 2 } else { 1 };
            victyx_core::i18n::display_width(&row.spans[i].text) as u16 * big
        };
        let mut wanted = edge.max(least);
        for row in &self.rows {
            if matches!(row.band, Band::Bars(_) | Band::Meter { .. } | Band::Rule) {
                continue;
            }
            let mut spans: Vec<(u16, u16)> =
                (0..row.spans.len()).map(|i| (row.spans[i].column, row.spans[i].column + width(row, i))).collect();
            spans.sort_unstable();
            let mut reach = 0u16;
            for (start, end) in spans {
                if end == edge && start > 0 && reach > 0 {
                    // Moved out by what it lacks, it ends that far past the edge.
                    wanted = wanted.max(edge + (reach + FIT_GAP).saturating_sub(start));
                } else {
                    wanted = wanted.max(end);
                }
                reach = reach.max(end);
            }
        }
        let moved = wanted - edge;
        if moved > 0 {
            for row in &mut self.rows {
                for i in 0..row.spans.len() {
                    if row.spans[i].column + width(row, i) == edge && row.spans[i].column > 0 {
                        row.spans[i].column += moved;
                    }
                }
            }
        }
        self.columns = wanted;
        self
    }
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]) and the middle of its top ([`show_at_top`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
}

const PLACES: [Place; 3] = [Place::Middle, Place::Corner, Place::Top];

/// A place's panel: whether it shows, and the panel with its number (one
/// more at each show, over all places).
struct Slot {
    shown: AtomicBool,
    panel: Mutex<Option<(u64, Content)>>,
}

/// Paints a picture for an output `width` x `height`: its size and its
/// pixels (RGBA in display values, rows top to bottom; the alpha is how
/// solid each pixel is over the frame), or none if it does not fit.
pub type Painter = std::sync::Arc<dyn Fn(u32, u32) -> Option<(u32, u32, Vec<[u8; 4]>)> + Send + Sync>;

/// What a place shows: a panel of text, or a picture painted by its owner.
#[derive(Clone)]
enum Content {
    Panel(Panel),
    Painted(Painter),
}

static SLOTS: [Slot; 3] = [const { Slot { shown: AtomicBool::new(false), panel: Mutex::new(None) } }; 3];
/// Whether any panel shows: the one thing the present reads while none does.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Held while a place's flag and [`SHOWN`] change together, so that one
/// place hiding does not clear [`SHOWN`] while the other is being shown.
static CHANGING: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

fn put(place: Place, panel: Panel) {
    put_content(place, Content::Panel(panel));
}

fn put_content(place: Place, panel: Content) -> u64 {
    let slot = &SLOTS[place as usize];
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *slot.panel.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, panel));
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    slot.shown.store(true, Ordering::Release);
    SHOWN.store(true, Ordering::Release);
    number
}

/// As [`show_painted`]; returns the number the picture stands under in the middle ([`hide_if`]).
fn show_painted_numbered(painter: Painter) -> u64 {
    put_content(Place::Middle, Content::Painted(painter))
}

/// Shows no panel in the middle, if what stands there is still the one numbered `number`:
/// something shown since (the settings menu) stays.
fn hide_if(number: u64) {
    let still = SLOTS[Place::Middle as usize].panel.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| p.0 == number);
    if still {
        take_away(Place::Middle);
    }
}

pub use painted::result::{Lap, lap_began, lap_done, tune_done};

/// A row of the tuning card (`victyx_ui::benchmark::Tuned`), for callers without the victyx crate.
pub fn painted_tuned(key: &'static str, english: &'static str, off_fps: f32, on_fps: f32, gain: f32, says: i8) -> victyx_ui::benchmark::Tuned {
    victyx_ui::benchmark::Tuned { key, english, off_fps, on_fps, gain, says }
}

/// The frame line's figures of the last second, for the benchmark card's shares.
pub(crate) fn benchmark_second(fps: f64, busy: Option<f64>, cap: f32) {
    painted::result::second(fps, busy, cap);
}

fn take_away(place: Place) {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    SLOTS[place as usize].shown.store(false, Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)), Ordering::Release);
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, panel);
}

/// Shows in the middle, from the next present on, the picture `painter`
/// paints for the output (called again on each show and output change).
pub fn show_painted(painter: Painter) {
    let _ = put_content(Place::Middle, Content::Painted(painter));
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    take_away(Place::Middle);
}

/// Whether the corner's panel is left out while something covers its place.
static CORNER_COVERED: AtomicBool = AtomicBool::new(false);

/// VIctyx: the corner's panel is not drawn while `covered` (the settings menu fills the output,
/// and the performance panel over its tabs is in the way of reading and of the mouse); it is
/// kept as it is and drawn again after.
pub fn cover_corner(covered: bool) {
    CORNER_COVERED.store(covered, Ordering::Release);
}

/// Shows in the corner, from the next present on, the picture `painter` paints.
pub(crate) fn show_painted_in_corner(painter: Painter) {
    let _ = put_content(Place::Corner, Content::Painted(painter));
}

/// Shows `panel` in the top left corner from the next present on, in place
/// of the one shown there.
pub(crate) fn show_in_corner(panel: Panel) {
    put(Place::Corner, panel);
}

/// Shows no panel in the corner from the next present on.
pub(crate) fn hide_corner() {
    take_away(Place::Corner);
}

/// Shows `panel` in the middle of the top from the next present on, in
/// place of the one shown there.
pub(crate) fn show_at_top(panel: Panel) {
    put(Place::Top, panel);
}

/// Shows in the middle of the top, from the next present on, the picture `painter` paints.
pub(crate) fn show_painted_at_top(painter: Painter) {
    let _ = put_content(Place::Top, Content::Painted(painter));
}

/// Whether the plain panels of text are asked for in place of VIctyx's painted ones
/// (`VICTYX_PANEL_PLAIN=1`).
pub(crate) fn plain_panels() -> bool {
    painted::plain()
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    take_away(Place::Top);
}

/// Whether a panel is to be drawn.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// A cell of the grid before scaling: the smoothed glyph (10 x 18) and a
/// pixel of space on either side and below it.
const CELL_W: u32 = 12;
const GLYPH_H: u32 = 18;
/// Rows' heights before scaling, and the panel's margin.
const ROW_H: u32 = 26;
const TITLE_H: u32 = 34;
const RULE_H: u32 = 12;
const MARGIN: u32 = 20;

/// How a panel is drawn: the scale of its pixels, and its spacing before
/// scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// Pixels of the picture for one before scaling; need not be whole.
    scale: f32,
    /// Around the rows, and between the panel's sides and its text.
    margin: u32,
    /// A plain row's height.
    row: u32,
    /// A line around the panel.
    border: bool,
}

impl Look {
    /// The settings menu's, at a whole scale.
    fn menu(scale: u32) -> Look {
        Look { scale: scale as f32, margin: MARGIN, row: ROW_H, border: true }
    }

    /// The corner panel's: closer set, with no line around it.
    fn corner(scale: f32) -> Look {
        Look { scale, margin: 12, row: 22, border: false }
    }

    /// A length before scaling, in the picture's pixels.
    fn px(&self, v: u32) -> u32 {
        (v as f32 * self.scale).round() as u32
    }
}

// VIctyx's colours, the launcher's and the painted menu's: near-black violet grounds, and the
// violet to magenta to orange gradient ([`accent`]) under a panel's title.
const BACKGROUND: [u8; 3] = [0x15, 0x0F, 0x22];
const BORDER: [u8; 3] = [0x4A, 0x38, 0x70];
const TITLE_BAND: [u8; 3] = [0x21, 0x17, 0x33];
const SELECTED_BAND: [u8; 3] = [0x36, 0x28, 0x4F];
const RULE: [u8; 3] = [0x2A, 0x1E, 0x42];
const MARK: [u8; 3] = [0xF3, 0xED, 0xFB];

fn tone(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading => [0xFF, 0xFF, 0xFF],
        Tone::Text => [0xE6, 0xDD, 0xF3],
        Tone::Dim => [0xA8, 0x98, 0xC2],
        Tone::Value => [0xFF, 0xB0, 0x67],
        Tone::Fixed => [0xEC, 0x78, 0xBE],
        Tone::Now => [0x84, 0xD6, 0xA0],
        Tone::Later => [0xFF, 0x8A, 0x3C],
        Tone::Rgb(colour) => colour,
    }
}

/// The gradient's colour `at` of its way across a panel (0 to 1): violet, magenta at 55 %, orange.
fn accent(at: f32) -> [u8; 3] {
    const STOPS: [[u8; 3]; 3] = [[0x8B, 0x45, 0xFF], [0xD4, 0x40, 0x9C], [0xFF, 0x8A, 0x3C]];
    let at = at.clamp(0.0, 1.0);
    let (a, b, t) = if at < 0.55 { (STOPS[0], STOPS[1], at / 0.55) } else { (STOPS[1], STOPS[2], (at - 0.55) / 0.45) };
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

fn row_height(band: &Band, look: &Look) -> u32 {
    match band {
        Band::Title => TITLE_H,
        Band::Rule => RULE_H,
        Band::Bars(_) | Band::Head => 2 * look.row,
        Band::Meter { thick, .. } => u32::from(*thick) + 3,
        Band::Plain | Band::Selected => look.row,
    }
}

/// Where the first row starts before scaling: a title row against the
/// border, any other a margin below it.
fn top(panel: &Panel, look: &Look) -> u32 {
    if panel.rows.first().is_some_and(|r| r.band == Band::Title) { 1 } else { look.margin }
}

/// The panel's size in pixels before scaling.
fn size(panel: &Panel, look: &Look) -> (u32, u32) {
    let width = 2 * look.margin + u32::from(panel.columns) * CELL_W;
    let height = top(panel, look) + look.margin + panel.rows.iter().map(|r| row_height(&r.band, look)).sum::<u32>();
    (width, height)
}

/// The largest whole scale at which the menu's panel fits the output, from
/// one for each 1080 rows of it; 0 if it does not fit at 1.
fn scale(panel: &Panel, width: u32, height: u32) -> u32 {
    let (w, h) = size(panel, &Look::menu(1));
    let mut s = (height / 1080).max(1);
    while s > 0 && (w * s > width || h * s > height) {
        s -= 1;
    }
    s
}

/// A panel drawn: `width` x `height` pixels, RGB, rows top to bottom.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    /// A painted picture's own pixels with their alpha: blended over the
    /// frame where the pass for it can be made (`blend`).
    pub(crate) rgba: Option<Vec<[u8; 4]>>,
}

impl Picture {
    /// A painted picture's colours alone, made from its own pixels where they are not yet: for
    /// the copy that is used where the picture cannot be blended over the frame.
    pub(crate) fn colours(&mut self) {
        if self.pixels.is_empty()
            && let Some(rgba) = &self.rgba
        {
            self.pixels = rgba.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
        }
    }
}

fn use_system_font(language: &str) -> bool {
    language == "ru"
}

/// Draws `panel` as `look` has it. An edge is its place before scaling
/// times the look's scale, rounded to a pixel. A glyph's pixels are laid
/// over the picture by how much of each of the picture's they cover, so
/// text keeps its shape at a scale that is not whole; at a whole scale
/// every pixel is covered wholly or not at all.
fn raster(panel: &Panel, look: Look, system_font: bool) -> Picture {
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![BACKGROUND; (width * height) as usize];
    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32, colour: [u8; 3]| {
        let (x0, x1) = (x0.min(width), x1.min(width));
        for y in y0..y1.min(height) {
            let row = (y * width) as usize;
            if x0 < x1 {
                pixels[row + x0 as usize..row + x1 as usize].fill(colour);
            }
        }
    };
    if look.border {
        fill(0, 0, width, one, BORDER);
        fill(0, height - one, width, height, BORDER);
        fill(0, 0, one, height, BORDER);
        fill(width - one, 0, width, height, BORDER);
    }
    let mut y = top(panel, &look);
    // Text, drawn once the bands are down: column, top before scaling, the
    // glyphs' size (1, or 2 for a head row's first span), text, colour.
    let mut texts: Vec<(u32, u32, u32, &str, [u8; 3])> = Vec::new();
    for row in &panel.rows {
        let rh = row_height(&row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        match &row.band {
            Band::Title => {
                fill(one, y0, width - one, y1, TITLE_BAND);
                // The gradient under the title, two lines thick.
                let thick = (2 * one).min(y1.saturating_sub(y0));
                for x in one..width.saturating_sub(one) {
                    fill(x, y1 - thick, x + 1, y1, accent(x as f32 / width.max(2) as f32));
                }
            }
            Band::Selected => fill(px(look.margin / 2), y0, width - px(look.margin / 2), y1, SELECTED_BAND),
            Band::Rule => {
                let line = px(y + rh / 2);
                fill(px(look.margin), line, width - px(look.margin), line + one, RULE);
            }
            Band::Bars(bars) => {
                // A baseline, and the bars standing on it in slots of three
                // (two of bar, one of gap) before scaling.
                let (left, right) = (look.margin, w - look.margin);
                let base = y + rh - 1;
                fill(px(left), px(base), px(right), y1, RULE);
                let shown = bars.len().min(((right - left) / 3) as usize);
                let mut x = right - shown as u32 * 3;
                for &(tall, tone_of) in &bars[bars.len() - shown..] {
                    let bar = (u32::from(tall) * (rh - 2) / 255).max(u32::from(tall > 0));
                    fill(px(x), px(base - bar), px(x + 2), px(base), tone(tone_of));
                    x += 3;
                }
                y += rh;
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let (left, right) = (px(look.margin), px(w - look.margin));
                let (top, bottom) = (px(y + 1), px(y + 1 + u32::from(*thick)));
                let bottom = bottom.max(top + 1);
                fill(left, top, right, bottom, RULE);
                let along = |at: u64| left + (at * u64::from(right - left) / u64::from(u16::MAX)) as u32;
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    fill(along(at), top, along(next), bottom, colour);
                    at = next;
                }
                if let Some(mark) = mark {
                    let x = along(u64::from(*mark)).min(right - one);
                    fill(x, y0, x + one, y1, MARK);
                }
                y += rh;
                continue;
            }
            Band::Plain | Band::Head => {}
        }
        // Glyphs sit in the middle of their row. In a head row the first
        // span's are twice the size and the others stand on its baseline (a
        // glyph's is 14 of its 18 rows down).
        let head = row.band == Band::Head;
        let first = y + rh.saturating_sub(GLYPH_H * if head { 2 } else { 1 }) / 2;
        for (n, span) in row.spans.iter().enumerate() {
            let (big, at) = match (head, n) {
                (true, 0) => (2, first),
                (true, _) => (1, first + 14),
                (false, _) => (1, first),
            };
            texts.push((u32::from(span.column), at, big, span.text.as_str(), tone(span.tone)));
        }
        y += rh;
    }

    // Both the bitmap and the system font give the fraction of the pixel covered.
    fn ink(pixel: &mut [u8; 3], colour: [u8; 3], cover: f32) {
        if cover == 1.0 {
            *pixel = colour;
        } else if cover > 0.0 {
            *pixel = std::array::from_fn(|n| {
                let under = f32::from(pixel[n]);
                (under + (f32::from(colour[n]) - under) * cover).round() as u8
            });
        }
    }

    let is_zh_tw = victyx_core::i18n::language() == "zh-TW";
    let system_font = cfg!(windows) && system_font;
    for (column, top, big, text, colour) in texts {
        let mut col = column;
        for c in text.chars() {
            let cw = victyx_core::i18n::char_width(c) as u32 * big;
            if col + cw > u32::from(panel.columns) {
                break;
            }
            if c == ' ' {
                col += cw;
                continue;
            }
            if c.is_ascii() && !system_font {
                let glyph = font::glyph(c);
                let left = look.margin + col * CELL_W + big;
                // The picture's pixels for one of the glyph's.
                let k = look.scale * big as f32;
                let (x0, y0) = (px(left), px(top));
                let x1 = px(left + glyph[0].len() as u32 * big).min(width);
                let y1 = px(top + GLYPH_H * big).min(height);
                // Each row of the glyph covers the same source columns. Compute their
                // bounds once, in strips so even a large heading needs no heap space.
                const STRIP: usize = 16;
                for left in (x0..x1).step_by(STRIP) {
                    let mut columns = [(0.0, 0.0, 0, 0); STRIP];
                    for (x, bounds) in (left..x1).zip(&mut columns) {
                        let (u0, u1) = ((x - x0) as f32 / k, (x + 1 - x0) as f32 / k);
                        *bounds = (u0, u1, u0 as usize, glyph[0].len().min(u1.ceil() as usize));
                    }
                    for y in y0..y1 {
                        let (v0, v1) = ((y - y0) as f32 / k, (y + 1 - y0) as f32 / k);
                        let row = &mut pixels[(y * width + left) as usize..(y * width + x1) as usize];
                        for (pixel, &(u0, u1, from, to)) in row.iter_mut().zip(&columns) {
                            let mut cover = 0.0f32;
                            for gy in (v0 as usize)..glyph.len().min(v1.ceil() as usize) {
                                let tall = v1.min(gy as f32 + 1.0) - v0.max(gy as f32);
                                for gx in from..to {
                                    if glyph[gy][gx] {
                                        cover += tall * (u1.min(gx as f32 + 1.0) - u0.max(gx as f32));
                                    }
                                }
                            }
                            let cover = (cover / ((u1 - u0) * (v1 - v0))).clamp(0.0, 1.0);
                            ink(pixel, colour, cover);
                        }
                    }
                }
            } else {
                let left = look.margin + col * CELL_W;
                let (x0, y0) = (px(left), px(top));
                let cell_w_px = px(cw * CELL_W).max(1);
                let cell_h_px = px(GLYPH_H * big).max(1);
                if let Some(mask) = font::rasterize_unicode(c, cell_w_px, cell_h_px, is_zh_tw) {
                    let x1 = (x0 + cell_w_px).min(width);
                    let y1 = (y0 + cell_h_px).min(height);
                    for y in y0..y1 {
                        let my = (y - y0) as usize;
                        for x in x0..x1 {
                            let mx = (x - x0) as usize;
                            let alpha = mask[my * cell_w_px as usize + mx];
                            if alpha > 0 {
                                ink(&mut pixels[(y * width + x) as usize], colour, f32::from(alpha) / 255.0);
                            }
                        }
                    }
                }
            }
            col += cw;
        }
    }
    Picture {
        width,
        height,
        pixels,
        rgba: None,
    }
}

/// How a back buffer's texel is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texel {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Four half floats; the colours are made linear.
    Rgba16f,
}

impl Texel {
    pub(crate) fn bytes(self) -> usize {
        if self == Texel::Rgba16f { 8 } else { 4 }
    }
}

/// An f32 in [0, 1] as an IEEE half (normal values and zero only).
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

/// Writes `picture` into `to`, rows `pitch` bytes apart, as `texel`s.
/// The colours are display values: stored as they are in the eight- and
/// ten-bit formats (which the title's frame fills with display values),
/// made linear for the float one.
///
/// # Safety
/// `to` must be writable for `pitch * picture.height` bytes, and `pitch`
/// at least `picture.width * texel.bytes()`.
pub(crate) unsafe fn encode(picture: &Picture, texel: Texel, to: *mut u8, pitch: usize) {
    // Each input channel is a byte. Convert its 256 possible values only once.
    static LINEAR: std::sync::LazyLock<[u16; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            half(if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
        })
    });
    for y in 0..picture.height as usize {
        let row = &picture.pixels[y * picture.width as usize..(y + 1) * picture.width as usize];
        // SAFETY: inside the caller's rows.
        let out = unsafe { to.add(y * pitch) };
        for (x, &[r, g, b]) in row.iter().enumerate() {
            // SAFETY: as above; `x` is below the width.
            unsafe {
                match texel {
                    Texel::Rgba8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([r, g, b, 255]),
                    Texel::Bgra8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([b, g, r, 255]),
                    Texel::Rgb10a2 => {
                        let ten = |v: u8| u32::from(v) * 1023 / 255;
                        let v = ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30;
                        out.add(4 * x).cast::<u32>().write_unaligned(v);
                    }
                    Texel::Rgba16f => {
                        let linear = &*LINEAR;
                        let v = [linear[r as usize], linear[g as usize], linear[b as usize], half(1.0)];
                        out.add(8 * x).cast::<[u16; 4]>().write_unaligned(v);
                    }
                }
            }
        }
    }
}

/// The panel to draw at `place`: its number, its picture and the look it
/// was drawn with (`look_of` gives it, or none if the panel does not fit),
/// unless it is the one numbered `drawn`. Drawn outside the place's lock,
/// which [`show`] takes.
fn picture(
    place: Place,
    drawn: u64,
    output: (u32, u32),
    squeeze_by: (f32, f32),
    draw: impl FnOnce(&Panel) -> Option<(Picture, u32)>,
) -> Option<(u64, Picture, u32)> {
    let (number, panel) = {
        let panel = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner());
        let (number, panel) = panel.as_ref()?;
        if *number == drawn {
            return None;
        }
        (*number, panel.clone())
    };
    match panel {
        Content::Panel(panel) => {
            let (picture, inset) = draw(&panel)?;
            Some((number, picture, inset))
        }
        Content::Painted(paint) => painted(place, number, output, squeeze_by, paint).map(|p| (number, p, 0)),
    }
}

/// What a painter's picture is asked for: the panel's number, the output and the squeeze.
type Asked = (u64, (u32, u32), (u32, u32));

/// A place's painting off the frame's path: what a thread paints now, and the last one done
/// (none: the painter gave no picture).
struct Painting {
    now: Option<Asked>,
    done: Option<(Asked, Option<Picture>)>,
}

static PAINTING: [Mutex<Painting>; 3] = [const { Mutex::new(Painting { now: None, done: None }) }; 3];

/// VIctyx: the picture `paint` makes for `place`, painted by a thread of its own and taken here
/// once done; none while it is painted (the place goes on showing what it showed).
///
/// A painter fills a picture on the processor: 26 to 29 ms for the F9 card at 4K (745 x 763),
/// more for the settings menu, and that was on the thread that presents: a long frame at every
/// change, twice a second with the card open (measured 12-09, `VICTYX_FEED_LINE=1`).
fn painted(place: Place, number: u64, output: (u32, u32), squeeze_by: (f32, f32), paint: Painter) -> Option<Picture> {
    let asked: Asked = (number, output, ((squeeze_by.0 * 4096.0) as u32, (squeeze_by.1 * 4096.0) as u32));
    let mut p = PAINTING[place as usize].lock().unwrap_or_else(|e| e.into_inner());
    if let Some((of, picture)) = p.done.as_mut() {
        if *of == asked {
            return picture.take();
        }
    }
    if p.now.is_some() {
        return None;
    }
    p.now = Some(asked);
    p.done = None;
    drop(p);
    let work = move || {
        let began = crate::heapfeed::say_line().then(std::time::Instant::now);
        let picture = paint(output.0, output.1)
            .filter(|(w, h, pixels)| *w != 0 && *h != 0 && pixels.len() == (*w * *h) as usize)
            .map(|(width, height, pixels)| {
                // (Its colours alone, `pixels`, are made only where the picture cannot be
                // blended: `Picture::colours`.)
                squeeze(Picture { width, height, pixels: Vec::new(), rgba: Some(pixels) }, squeeze_by.0, squeeze_by.1)
            });
        if let (Some(began), Some(picture)) = (began, picture.as_ref()) {
            // (Measuring, `VICTYX_FEED_LINE=1`: how long a change waits for its picture.)
            tracing::info!("overlay: a panel of {} x {} painted in {:.1} ms, off the frame's path", picture.width, picture.height, began.elapsed().as_secs_f64() * 1e3);
        }
        let mut p = PAINTING[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        (p.now, p.done) = (None, Some((asked, picture)));
    };
    if std::thread::Builder::new().name("overlay paint".into()).spawn(work).is_err() {
        PAINTING[place as usize].lock().unwrap_or_else(|e| e.into_inner()).now = None;
    }
    None
}

/// `picture` made `fx` as wide and `fy` as high, each pixel the mean of what it covers:
/// the window stretches the swap chain's buffer to another shape (a monitor wider than
/// 16:9), and the title's picture is drawn narrower to make up for it
/// (`planes::aspect_viewport`); so is a panel, or the window would stretch it.
fn squeeze(picture: Picture, fx: f32, fy: f32) -> Picture {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let nw = ((w as f32 * fx).round() as usize).clamp(1, w.max(1));
    let nh = ((h as f32 * fy).round() as usize).clamp(1, h.max(1));
    if nw == w && nh == h {
        return picture;
    }
    // Each of `to` taking the mean of the `from` it covers, along one axis.
    fn weights(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                (a.floor() as usize..(b.ceil() as usize).min(from))
                    .map(|j| (j, ((j + 1) as f32).min(b) - (j as f32).max(a)))
                    .filter(|&(_, wt)| wt > 0.0)
                    .map(|(j, wt)| (j, wt / step))
                    .collect()
            })
            .collect()
    }
    // The pixels of `N` channels, `w` x `h`, made `nw` x `nh`.
    fn resample<const N: usize>(from: &[[u8; N]], (w, h): (usize, usize), (nw, nh): (usize, usize)) -> Vec<[u8; N]> {
        let wx = weights(w, nw);
        // Only narrower (a window a little off 16:9, the usual case): one pass, straight to
        // bytes. (VIctyx: the two passes through floats with a `round` call per channel took
        // some 200 ms for the settings menu at 1440p, 12-09.)
        if nh == h {
            let mut pixels = vec![[0u8; N]; nw * h];
            let rows = |first: usize, out: &mut [[u8; N]]| {
                for (y, out) in out.chunks_exact_mut(nw).enumerate() {
                    let row = &from[(first + y) * w..(first + y + 1) * w];
                    for (to, taps) in out.iter_mut().zip(&wx) {
                        let mut sum = [0.5f32; N];
                        for &(j, wt) in taps {
                            let p = row[j];
                            for n in 0..N {
                                sum[n] += f32::from(p[n]) * wt;
                            }
                        }
                        *to = sum.map(|v| v as u8);
                    }
                }
            };
            // A whole screen's rows (the settings menu) are shared between a few threads for
            // the moment it takes: each its band of rows, nothing shared but what is read.
            let bands = if nw * h >= 1 << 20 { std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4) } else { 1 };
            let band = h.div_ceil(bands).max(1);
            std::thread::scope(|s| {
                for (i, out) in pixels.chunks_mut(band * nw).enumerate() {
                    let rows = &rows;
                    s.spawn(move || rows(i * band, out));
                }
            });
            return pixels;
        }
        let wy = weights(h, nh);
        let mut across = vec![[0f32; N]; nw * h];
        for y in 0..h {
            for (x, taps) in wx.iter().enumerate() {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = from[y * w + j];
                    for n in 0..N {
                        sum[n] += f32::from(p[n]) * wt;
                    }
                }
                across[y * nw + x] = sum;
            }
        }
        let mut pixels = vec![[0u8; N]; nw * nh];
        for (y, taps) in wy.iter().enumerate() {
            for x in 0..nw {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = across[j * nw + x];
                    for n in 0..N {
                        sum[n] += p[n] * wt;
                    }
                }
                // (Rounded by the half added and the cast, which stops at 0 and 255.)
                pixels[y * nw + x] = sum.map(|v| (v + 0.5) as u8);
            }
        }
        pixels
    }
    let rgba = picture.rgba.as_deref().map(|p| resample(p, (w, h), (nw, nh)));
    let pixels = match &rgba {
        // (A painted picture's colours alone are made where they are needed: `Picture::colours`.)
        Some(_) => Vec::new(),
        None => resample(&picture.pixels, (w, h), (nw, nh)),
    };
    Picture { width: nw as u32, height: nh as u32, pixels, rgba }
}

/// Where the title's picture is drawn in the output, in its pixels: all of it, or what the
/// bars of a window of another shape leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawing {
    pub(crate) left: u32,
    pub(crate) top: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Drawing {
    fn of(width: u32, height: u32) -> Drawing {
        match crate::planes::aspect_viewport([width, height]) {
            Some(vp) => {
                let (left, top) = ((vp.TopLeftX.round() as u32).min(width), (vp.TopLeftY.round() as u32).min(height));
                Drawing { left, top, width: (vp.Width.round() as u32).min(width - left), height: (vp.Height.round() as u32).min(height - top) }
            }
            None => Drawing { left: 0, top: 0, width, height },
        }
    }
}

/// The output the panels were last drawn on (width, height).
static OUTPUT: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// A point of the window, as shares of its inside, as shares of the drawn picture: the two
/// differ where the window has bars, and a point on a bar is outside 0 to 1.
pub fn in_picture(x: f32, y: f32) -> (f32, f32) {
    let output = (OUTPUT[0].load(Ordering::Relaxed), OUTPUT[1].load(Ordering::Relaxed));
    let Some(client) = crate::host::shown_client_size().filter(|_| output.0 > 0 && output.1 > 0) else { return (x, y) };
    let [left, top, wide, high] = crate::planes::picture_area(client, output);
    ((x - left) / wide, (y - top) / high)
}

/// How much narrower (or lower) a panel is drawn on an output `width` x `height`, so that
/// the window's stretch gives it back its shape, in 4096ths: `(4096, 4096)` when the
/// window has the buffer's shape.
fn squeeze_of(width: u32, height: u32) -> (u32, u32) {
    match crate::planes::aspect_viewport([width, height]) {
        Some(vp) if width > 0 && height > 0 => (
            ((vp.Width / width as f32) * 4096.0).round().clamp(256.0, 4096.0) as u32,
            ((vp.Height / height as f32) * 4096.0).round().clamp(256.0, 4096.0) as u32,
        ),
        _ => (4096, 4096),
    }
}

pub(crate) use copy::record;

/// A painted picture blended over the back buffer by each pixel's alpha:
/// one triangle whose pixel shader reads the picture from an upload
/// buffer (after Darner's see-through pass, host/overlay.rs).
mod blend {
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::s;

    use crate::host::{Host, transition};

    const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), SRV(t0)"
cbuffer Set : register(b0) { uint left; uint top; uint pitch; uint linear_light; uint wide; uint high; uint pq; float paper_white; };
ByteAddressBuffer picture : register(t0);
static const float PQ_M1 = 0.1593017578125, PQ_M2 = 78.84375;
static const float PQ_C1 = 0.8359375, PQ_C2 = 18.8515625, PQ_C3 = 18.6875;
static const float3x3 BT709_TO_BT2020 = {
    0.6274039, 0.3292830, 0.0433131,
    0.0690973, 0.9195404, 0.0113623,
    0.0163914, 0.0880133, 0.8955953,
};
[RootSignature(RS)]
float4 corner(uint i : SV_VertexID) : SV_Position {
    return float4(float(i & 1) * 4.0 - 1.0, float(i >> 1) * 4.0 - 1.0, 0.0, 1.0);
}
[RootSignature(RS)]
float4 shade(float4 at : SV_Position) : SV_Target {
    // Kept inside the picture: helper lanes past its edge must not read
    // outside the buffer (a root view has no bounds check).
    uint2 p = uint2(clamp(int2(at.xy) - int2(left, top), int2(0, 0), int2(wide, high) - 1));
    uint word = picture.Load(p.y * pitch + p.x * 4);
    float4 c = float4(word & 255, (word >> 8) & 255, (word >> 16) & 255, word >> 24) / 255.0;
    if (linear_light != 0) {
        float3 lo = c.rgb / 12.92;
        float3 hi = pow((c.rgb + 0.055) / 1.055, 2.4);
        c.rgb = lerp(hi, lo, step(c.rgb, 0.04045));
    }
    if (pq != 0) {
        c.rgb = mul(BT709_TO_BT2020, pow(c.rgb, 2.2)) * (paper_white / 10000.0);
        float3 q = pow(saturate(c.rgb), PQ_M1);
        c.rgb = pow((PQ_C1 + PQ_C2 * q) / (1 + PQ_C3 * q), PQ_M2);
    }
    return c;
}
"#;

    struct Pass {
        root: ID3D12RootSignature,
        vs: Vec<u8>,
        ps: Vec<u8>,
        made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
    }
    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Pass {}
    // SAFETY: as above.
    unsafe impl Sync for Pass {}

    fn pass(host: &Host) -> Option<&'static Pass> {
        static PASS: OnceLock<Option<Pass>> = OnceLock::new();
        PASS.get_or_init(|| {
            let made = || -> windows::core::Result<Pass> {
                let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
                let ps = crate::host::compile(SOURCE, s!("shade"), s!("ps_5_1"))?;
                // SAFETY: the root signature is inside the pixel shader.
                let root: ID3D12RootSignature = unsafe { host.device.CreateRootSignature(0, &ps[..])? };
                Ok(Pass { root, vs, ps, made: Mutex::default() })
            };
            made().inspect_err(|e| tracing::warn!(error = %e, "overlay: no blend pass, the menu is drawn solid")).ok()
        })
        .as_ref()
    }

    fn pipeline(host: &Host, pass: &Pass, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = pass.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format.0) {
            return p.clone();
        }
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: 0x7,
            ..Default::default()
        };
        let mut formats = [DXGI_FORMAT(0); 8];
        formats[0] = format;
        // SAFETY: the description points at live data and never releases its pointer.
        let p = unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&pass.root),
                VS: code(&pass.vs[..]),
                PS: code(&pass.ps[..]),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formats,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            host.device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&desc)
        }
        .inspect_err(|e| tracing::warn!(error = %e, format = format.0, "overlay: no blend pipeline for this format"))
        .ok();
        made.push((format.0, p.clone()));
        p
    }

    fn takes(format: DXGI_FORMAT) -> bool {
        [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT]
            .contains(&format)
    }

    /// Whether a picture can be blended over a back buffer of `format`.
    pub(super) fn ready(host: &Host, format: DXGI_FORMAT) -> bool {
        takes(format) && pass(host).is_some_and(|p| pipeline(host, p, format).is_some())
    }

    /// Records `picture` (RGBA rows `pitch` bytes apart, `size` pixels)
    /// blended over `back` (a copy destination, left so) at `at`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        (width, height): (u32, u32),
        picture: &ID3D12Resource,
        pitch: u32,
        at: (u32, u32),
        size: (u32, u32),
    ) -> bool {
        if !takes(format) || at.0 >= width || at.1 >= height {
            return false;
        }
        let Some(pass) = pass(host) else { return false };
        let Some(pipeline) = pipeline(host, pass, format) else { return false };
        let rtv = host.rtv(0, Some(back), None);
        let linear = u32::from(format == DXGI_FORMAT_R16G16B16A16_FLOAT);
        let pq = u32::from(format == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active());
        let words = [at.0, at.1, pitch, linear, size.0.max(1), size.1.max(1), pq, crate::hdr::paper_white().to_bits()];
        let rect = RECT {
            left: at.0 as i32,
            top: at.1 as i32,
            right: (at.0 + size.0).min(width) as i32,
            bottom: (at.1 + size.1).min(height) as i32,
        };
        // SAFETY: an open list; live resources; the pass lives as long as the process.
        unsafe {
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            list.SetGraphicsRootSignature(&pass.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetGraphicsRootShaderResourceView(1, picture.GetGPUVirtualAddress());
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[rect]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
        true
    }
}

/// The copy of the drawn panel into the back buffer (D3D12).
mod copy {
    use std::sync::Mutex;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::Interface as _;

    use super::{Look, PLACES, Panel, Picture, Place, SLOTS, Texel, encode, picture, raster, scale, size, squeeze, squeeze_of, use_system_font};

    /// A place's drawn panel: an upload buffer laid out as a texture of the
    /// back buffer's format, for one output, and the number of the panel in
    /// it. A changed panel is drawn into a new buffer; the one before lives
    /// on with the lists that copy from it.
    struct Drawn {
        output: (u32, u32, i32, (u32, u32)),
        buffer: Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
        number: u64,
        /// How far the picture stands in from the output's edges (the
        /// corner's panel).
        inset: u32,
        /// The buffer holds RGBA blended over the frame, not a texture copied.
        blend: bool,
        /// VIctyx: the place's upload buffers, kept mapped and written again in turn (the one
        /// shown and one more): each with where it is mapped and its size.
        kept: Vec<(ID3D12Resource, usize, u64)>,
    }

    impl Drawn {
        /// A mapped upload buffer of `size` bytes for the place's next picture: the kept one
        /// that is not shown now, if it is large enough, else a new one (kept in the other's
        /// place).
        ///
        /// A painted panel changes twice a second and its picture is megabytes at 4K (the F9
        /// card, the settings menu); a new buffer for each change was a long frame each time,
        /// seen as a bar every half second in the card's own graph. The buffer written here
        /// was last read by the lists of the frames before the shown one took its place, a
        /// repaint ago.
        fn buffer_for(&mut self, host: &crate::host::Host, size: u64) -> Option<(ID3D12Resource, *mut u8)> {
            let shown = self.buffer.as_ref().map(|b| b.0.as_raw());
            if let Some((resource, data, _)) = self.kept.iter().find(|k| k.2 >= size && Some(k.0.as_raw()) != shown) {
                return Some((resource.clone(), *data as *mut u8));
            }
            let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, size)?;
            self.kept.retain(|k| Some(k.0.as_raw()) == shown);
            self.kept.push((resource.clone(), data as usize, size));
            Some((resource, data))
        }
    }

    /// Says, when it goes, how long a changed panel took the present: its picture, and with
    /// the upload the whole.
    struct PanelCost(std::time::Instant, std::time::Duration, u32, u32);

    impl Drop for PanelCost {
        fn drop(&mut self) {
            tracing::info!(
                "overlay: a changed panel of {} x {} took the present {:.2} ms ({:.2} for its picture)",
                self.2,
                self.3,
                self.0.elapsed().as_secs_f64() * 1e3,
                self.1.as_secs_f64() * 1e3
            );
        }
    }

    /// Between the corner's panel and the output's edges, before scaling.
    const CORNER_INSET: u32 = 16;

    /// The scale the corner's panel is drawn at: the monitor's scale for
    /// text (its DPI over 96) times how much the picture is stretched into
    /// the window, so that the panel is as large on the screen as the
    /// system's setting asks of text. At 96 DPI it is 3/4: the font's lines
    /// are 18 pixels, a little above the system's own text. In eighths, so
    /// that the panel's edges fall the same from one drawing to the next.
    fn corner_scale(back_height: u32) -> f32 {
        const AT_96_DPI: f32 = 0.75;
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, back_height));
        let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
        ((dpi as f32 / 96.0 * AT_96_DPI * stretch * 8.0).round() / 8.0).clamp(0.5, 4.0)
    }

    static DRAWN: [Mutex<Option<Drawn>>; 3] = [const { Mutex::new(None) }; 3];

    fn texel(format: DXGI_FORMAT) -> Option<Texel> {
        Some(match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => Texel::Rgba8,
            DXGI_FORMAT_B8G8R8A8_UNORM => Texel::Bgra8,
            DXGI_FORMAT_R10G10B10A2_UNORM => Texel::Rgb10a2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => Texel::Rgba16f,
            _ => return None,
        })
    }

    /// Records into `list` the copies of the panels shown into `back` (in
    /// the copy-destination state, `width` x `height` of `format`), drawing
    /// a panel first if it changed. Returns the buffers copied from, which
    /// the caller keeps until the list has run; `None` if nothing was
    /// recorded.
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<Vec<ID3D12Resource>> {
        let texel = texel(format)?;
        let buffers: Vec<ID3D12Resource> = PLACES
            .iter()
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter(|&&place| place != Place::Corner || !super::CORNER_COVERED.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| record_one(host, list, back, format, texel, width, height, place))
            .collect();
        (!buffers.is_empty()).then_some(buffers)
    }

    pub(super) fn draw_place(
        place: Place,
        panel: &Panel,
        output: (u32, u32),
        corner: f32,
        system_font: bool,
    ) -> Option<(Picture, u32)> {
        let (width, height) = output;
        match place {
            Place::Middle => {
                let s = scale(panel, width, height);
                (s > 0).then_some(())?;
                Some((raster(panel, Look::menu(s), system_font), 0))
            }
            Place::Corner | Place::Top => {
                let look = Look::corner(corner);
                let (w, h) = size(panel, &look);
                (look.px(w + 2 * CORNER_INSET) <= width && look.px(h + 2 * CORNER_INSET) <= height).then_some(())?;
                Some((raster(panel, look, system_font), look.px(CORNER_INSET)))
            }
        }
    }

    /// [`record`] for the panel at `place`.
    #[allow(clippy::too_many_arguments)]
    fn record_one(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        texel: Texel,
        width: u32,
        height: u32,
        place: Place,
    ) -> Option<ID3D12Resource> {
        super::OUTPUT[0].store(width, std::sync::atomic::Ordering::Relaxed);
        super::OUTPUT[1].store(height, std::sync::atomic::Ordering::Relaxed);
        let mut drawn = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        let sq = squeeze_of(width, height);
        let output = (width, height, format.0, sq);
        if drawn.as_ref().is_some_and(|d| d.output != output) {
            *drawn = None;
        }
        let d = drawn.get_or_insert_with(|| Drawn { output, buffer: None, number: 0, inset: 0, blend: false, kept: Vec::new() });
        let (fx, fy) = (sq.0 as f32 / 4096.0, sq.1 as f32 / 4096.0);
        let system_font = use_system_font(victyx_core::i18n::language());
        let draw = |panel: &Panel| {
            let (picture, inset) = draw_place(place, panel, (width, height), corner_scale(height), system_font)?;
            Some((squeeze(picture, fx, fy), inset))
        };
        let began = std::time::Instant::now();
        let changed = picture(place, d.number, (width, height), (fx, fy), draw);
        let pictured = began.elapsed();
        if let Some((number, picture, inset)) = changed {
            // (Measuring, `VICTYX_FEED_LINE=1`: what a changed panel costs the present.)
            let _said = crate::heapfeed::say_line().then(|| PanelCost(began, pictured, picture.width, picture.height));
            if let Some(rgba) = picture.rgba.as_ref().filter(|_| super::blend::ready(host, format)) {
                let pitch = u64::from(picture.width) * 4;
                let (resource, data) = d.buffer_for(host, pitch * u64::from(picture.height))?;
                // SAFETY: the new buffer, mapped, holds the picture's rows; nothing reads it yet.
                unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr().cast::<u8>(), data, rgba.len() * 4) };
                let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        Width: picture.width,
                        Height: picture.height,
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                };
                d.buffer = Some((resource, footprint));
                d.number = number;
                d.inset = 0;
                d.blend = true;
                return blended(host, list, back, format, width, height, d, place);
            }
            d.blend = false;
            let mut picture = picture;
            picture.colours();
            let pitch = (picture.width as u64 * texel.bytes() as u64)
                .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
            let (resource, data) = d.buffer_for(host, pitch * u64::from(picture.height))?;
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: picture.width,
                    Height: picture.height,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            };
            // SAFETY: the new buffer, mapped, is `pitch` bytes a row for the
            // picture's rows, and nothing reads it yet.
            unsafe { encode(&picture, texel, data, pitch as usize) };
            d.buffer = Some((resource, footprint));
            d.number = number;
            d.inset = inset;
        }
        if d.blend {
            return blended(host, list, back, format, width, height, d, place);
        }
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        let inset = d.inset;
        if f.Width + inset > width || f.Height + inset > height {
            return None;
        }
        let (x, y) = match place {
            Place::Middle => ((width - f.Width) / 2, (height - f.Height) / 2),
            Place::Corner => super::panels::place((f.Width, f.Height), (width, height), super::Drawing::of(width, height), inset),
            Place::Top => ((width - f.Width) / 2, (super::Drawing::of(width, height).top + inset).min(height - f.Height)),
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(back) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list; the back buffer is a copy destination and
        // holds the footprint at (x, y); the caller keeps the buffer until
        // the list has run.
        unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };
        Some(buffer.clone())
    }

    /// The painted picture in `d`, blended over the middle of the output.
    fn blended(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        d: &Drawn,
        place: Place,
    ) -> Option<ID3D12Resource> {
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        if f.Width > width || f.Height > height {
            return None;
        }
        let at = match place {
            Place::Corner => super::panels::place((f.Width, f.Height), (width, height), super::Drawing::of(width, height), (14 * height).div_ceil(941)),
            // (A picture for the top brings the room over it with it.)
            Place::Top => ((width - f.Width) / 2, super::Drawing::of(width, height).top.min(height - f.Height)),
            Place::Middle => ((width - f.Width) / 2, (height - f.Height) / 2),
        };
        super::blend::draw(host, list, back, format, (width, height), buffer, f.RowPitch, at, (f.Width, f.Height))
            .then(|| buffer.clone())
    }

}

#[cfg(test)]
mod look_tests {
    use super::{BACKGROUND, Band, Look, Panel, Row, Span, TITLE_BAND, Tone, accent, raster};

    #[test]
    fn a_titled_panel_carries_the_gradient_under_its_title() {
        let panel = Panel {
            columns: 30,
            rows: vec![
                Row { band: Band::Title, spans: vec![Span { column: 0, text: "VIctyx".into(), tone: Tone::Heading }] },
                Row { band: Band::Plain, spans: vec![Span { column: 0, text: "row".into(), tone: Tone::Text }] },
            ],
        };
        let p = raster(&panel, Look::menu(1), false);
        let at = |x: u32, y: u32| p.pixels[(y * p.width + x) as usize];
        // The title band, then its last two lines in the gradient: violet at the left, orange at the right.
        assert_eq!(at(p.width / 2, 2), TITLE_BAND);
        let (left, right) = (at(2, super::TITLE_H - 1), at(p.width - 3, super::TITLE_H - 1));
        assert_eq!(left, accent(2.0 / p.width as f32));
        assert!(left[2] > left[0] && right[0] > right[2], "{left:?} {right:?}");
        // Below the rows: the ground.
        assert_eq!(at(p.width / 2, p.height - 3), BACKGROUND);
    }
}

#[cfg(test)]
mod tests {
    use super::{Band, Panel, Row, Span, Tone};

    fn row(spans: &[(u16, &str)]) -> Row {
        Row {
            band: Band::Plain,
            spans: spans.iter().map(|&(column, text)| Span { column, text: text.into(), tone: Tone::Text }).collect(),
        }
    }

    fn columns(row: &Row) -> Vec<u16> {
        row.spans.iter().map(|s| s.column).collect()
    }

    #[test]
    fn float_overlay_preserves_every_channel_value_and_row_padding() {
        // The original per-channel transfer, evaluated directly for each sample.
        let reference = |v: u8| {
            let c = f32::from(v) / 255.0;
            super::half(if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
        };
        let picture = super::Picture {
            width: 128,
            height: 2,
            pixels: (0..=255u8).map(|v| [v, !v, v.rotate_left(3)]).collect(),
            rgba: None,
        };
        let pitch = 128 * 8 + 7;
        let mut actual = vec![0xa5; 1 + pitch * 2];
        let mut expected = actual.clone();
        for (i, &[r, g, b]) in picture.pixels.iter().enumerate() {
            let at = 1 + (i / 128) * pitch + (i % 128) * 8;
            for (k, word) in [reference(r), reference(g), reference(b), 0x3c00].into_iter().enumerate() {
                expected[at + k * 2..at + k * 2 + 2].copy_from_slice(&word.to_le_bytes());
            }
        }
        // SAFETY: the deliberately unaligned destination has two full pitches of writable space.
        unsafe { super::encode(&picture, super::Texel::Rgba16f, actual.as_mut_ptr().add(1), pitch) };
        assert_eq!(actual, expected);
    }

    /// `cargo test --release -p victyx-gpu --lib bench_overlay_fp16 -- --ignored --nocapture`
    #[test]
    #[ignore = "benchmark"]
    fn bench_overlay_fp16() {
        use std::hint::black_box;
        let picture = super::Picture {
            width: 288,
            height: 192,
            pixels: (0..288 * 192).map(|i| [i as u8, (i / 5) as u8, (i / 29) as u8]).collect(),
            rgba: None,
        };
        let pitch = picture.width as usize * super::Texel::Rgba16f.bytes();
        let mut output = vec![0; pitch * picture.height as usize];
        let mut encode = || {
            // SAFETY: output holds every row at eight bytes per pixel.
            unsafe { super::encode(black_box(&picture), super::Texel::Rgba16f, output.as_mut_ptr(), pitch) };
            black_box(&output);
        };
        encode();
        let start = std::time::Instant::now();
        for _ in 0..64 {
            encode();
        }
        println!("288 x 192 FP16 overlay in {:?} per encode", start.elapsed() / 64);
    }

    #[test]
    fn a_panel_whose_labels_fit_keeps_its_width() {
        let panel = Panel { columns: 30, rows: vec![row(&[(0, "named by no pool"), (24, "504 MB")])] }.fit(0);
        assert_eq!(panel.columns, 30);
        assert_eq!(columns(&panel.rows[0]), [0, 24]);
    }

    #[test]
    fn a_long_label_widens_the_panel_and_moves_its_value_out() {
        let panel = Panel {
            columns: 30,
            rows: vec![row(&[(0, "não nomeada por nenhum pool"), (24, "504 MB")]), row(&[(0, "RAM"), (24, "6.3 GB")])],
        }
        .fit(0);
        // 27 columns of label, two clear, six of value.
        assert_eq!(panel.columns, 35);
        assert_eq!(columns(&panel.rows[0]), [0, 29]);
        assert_eq!(columns(&panel.rows[1]), [0, 29]);
    }

    #[test]
    fn a_title_past_the_edge_widens_the_panel() {
        let panel = Panel { columns: 40, rows: vec![row(&[(0, "Carregando cache de pipelines"), (27, "46016 / 84251")])] }
            .fit(0);
        assert_eq!(panel.columns, 44);
        assert_eq!(columns(&panel.rows[0]), [0, 31]);
    }

    #[test]
    fn the_width_does_not_fall_under_the_least_asked() {
        let panel = Panel { columns: 30, rows: vec![row(&[(0, "RAM"), (24, "6.3 GB")])] }.fit(33);
        assert_eq!(panel.columns, 33);
        assert_eq!(columns(&panel.rows[0]), [0, 27]);
    }

    #[test]
    fn a_head_rows_large_figure_counts_twice() {
        let head = Row {
            band: Band::Head,
            spans: vec![
                Span { column: 0, text: "144".into(), tone: Tone::Heading },
                Span { column: 7, text: "(288)".into(), tone: Tone::Text },
                Span { column: 13, text: "fps".into(), tone: Tone::Dim },
                Span { column: 23, text: "6.9 ms".into(), tone: Tone::Value },
            ],
        };
        let panel = Panel { columns: 29, rows: vec![head] }.fit(0);
        assert_eq!(panel.columns, 29);
    }

    #[test]
    fn enlarged_bitmap_text_keeps_every_column_of_each_glyph() {
        let panel = Panel { columns: 5, rows: vec![row(&[(0, "W8Q@M")])] };
        let draw = |scale| super::raster(&panel, super::Look::corner(scale), false);
        let small = draw(1.0);
        assert!(small.pixels.iter().any(|&p| p != super::BACKGROUND));
        // At 3x a ten-column glyph crosses a strip boundary and ends partway through the next.
        let large = draw(3.0);
        assert_eq!((large.width, large.height), (3 * small.width, 3 * small.height));
        for (y, line) in large.pixels.chunks_exact(large.width as usize).enumerate() {
            for (x, pixel) in line.iter().enumerate() {
                assert_eq!(*pixel, small.pixels[y / 3 * small.width as usize + x / 3], "at {x}, {y}");
            }
        }
    }

    /// `cargo test --release -p victyx-gpu --lib bench_overlay_text -- --ignored --nocapture`
    #[test]
    #[ignore = "benchmark"]
    fn bench_overlay_text() {
        use std::hint::black_box;
        let panel = Panel {
            columns: 24,
            rows: (0..12).map(|_| row(&[(0, "Frame time"), (16, "16.67 ms")])).collect(),
        };
        for scale in [0.75, 1.125, 2.25, 3.0] {
            let draw = || black_box(super::raster(black_box(&panel), super::Look::corner(scale), false));
            drop(draw());
            let start = std::time::Instant::now();
            for _ in 0..24 {
                drop(draw());
            }
            println!("Overlay text at {scale}x in {:?} per panel", start.elapsed() / 24);
        }
    }

    #[test]
    fn russian_system_font_applies_to_all_places() {
        assert!(super::use_system_font("ru"));
        for tag in ["en", "de", "uk", "zh-CN"] {
            assert!(!super::use_system_font(tag), "unexpected system_font for {tag}");
        }

        let panel = Panel {
            columns: 36,
            rows: vec![
                row(&[(0, "FPS 144"), (14, "6.9 ms")]),
                row(&[(0, "Память"), (14, "6.3 GB")]),
            ],
        };
        let mut corner_pic = None;
        let mut top_pic = None;
        for place in [super::Place::Middle, super::Place::Corner, super::Place::Top] {
            let (ru_pic, ru_inset) = super::copy::draw_place(place, &panel, (1920, 1080), 0.75, true).expect("fits");
            let (bitmap_pic, bitmap_inset) = super::copy::draw_place(place, &panel, (1920, 1080), 0.75, false).expect("fits");
            assert_eq!(ru_inset, bitmap_inset);
            assert!(ru_pic.pixels.iter().any(|&p| p != super::BACKGROUND), "{place:?} drew nothing");
            if cfg!(windows) {
                assert_ne!(
                    ru_pic.pixels, bitmap_pic.pixels,
                    "{place:?} must switch ASCII cells to the system font when enabled"
                );
            } else {
                assert_eq!(ru_pic.pixels, bitmap_pic.pixels);
            }
            if place == super::Place::Corner {
                corner_pic = Some(ru_pic.pixels);
            } else if place == super::Place::Top {
                top_pic = Some(ru_pic.pixels);
            }
        }
        assert_eq!(corner_pic, top_pic, "Corner and Top should share identical raster styling");

        let ascii_only = Panel { columns: 16, rows: vec![row(&[(0, "VRAM 144 FPS")])] };
        let ru_ascii = super::raster(&ascii_only, super::Look::corner(0.75), true);
        let bmp_ascii = super::raster(&ascii_only, super::Look::corner(0.75), false);
        assert!(bmp_ascii.pixels.iter().any(|&p| p != super::BACKGROUND));
        if cfg!(windows) {
            assert_ne!(ru_ascii.pixels, bmp_ascii.pixels);
        }
    }
}
