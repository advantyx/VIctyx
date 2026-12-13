// Ported from the author's own panels for VIctory and Darner (their `hud.rs`): the palette.
//! What a painted panel is drawn from: the figures of the moment ([`Snapshot`]) and the palette.

/// The figures a painted panel is drawn from, taken every half second.
#[derive(Clone)]
pub struct Snapshot {
    /// The title's frame rate, its frame time and the 1 % low's rate.
    pub fps: f64,
    pub frame_ms: f64,
    pub low1_fps: f64,
    /// Frame generation: frames shown for each of the title's (0: off), and whether it is AMD's.
    pub generation: (u32, bool),
    /// The frames a second the screen shows (generated ones included).
    pub screen_fps: f64,
    /// Whether any frame counts yet (until then the figures show "--").
    pub counted: bool,
    pub height: u32,
    /// The last frames' times (ms), oldest first, for VIctyx's panel's graph.
    pub recent: Vec<f32>,
    /// The card's busy share of the last second in percent, where it is known.
    pub busy: Option<f32>,
    /// The medium panel's further figures (none: the small panel's snapshot).
    pub more: Option<crate::card::More>,
    /// The large panel's (none: not the large panel's snapshot).
    pub detail: Option<crate::detail::Detail>,
    /// How the player has the panels set.
    pub style: crate::Style,
}

// Palette (sRGB 0..255), the settings menu's.
pub const O_WHITE: [u8; 3] = [255, 255, 255];
pub const O_LABEL: [u8; 3] = [213, 162, 212];
pub const O_CYAN: [u8; 3] = [253, 116, 175];
