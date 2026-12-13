//! VIctyx's own parts, apart from the engine it runs on.
//!
//! Everything here works from plain figures handed in and knows nothing of D3D12, the title or
//! the layer's state: the engine gathers a [`Snapshot`] or a [`benchmark::Lap`] and gets a
//! picture back; it tells [`held::held_by`] a rate, a busy share and a cap and gets what holds
//! the rate. So each part is tested and looked at by itself (`VICTYX_PANEL_PICTURES=<folder>`
//! makes the tests write their pictures), and the engine's files hold only the gathering and
//! the showing.
//!
//! - [`canvas`]: a premultiplied picture with Windows' own fonts drawn into it.
//! - [`capsule`]: the small performance panel, with the palette and the round box all the
//!   panels share.
//! - [`card`]: the medium performance panel (F9).
//! - [`detail`]: the large performance panel: the frames over time.
//! - [`benchmark`]: the card a lap of the moving benchmark ends with, and its JSON.
//! - [`small`]: the plain one-line panel of before (`VICTYX_PANEL_PLAIN=1`).
//! - [`sheet`]: a whole-screen picture for a menu, shapes and Windows' letters.
//! - [`menu`]: the settings menu's picture, from a plain view of its rows.
//! - [`progress`]: the card of what is made before the game can be played.
//! - [`meter`]: the frames a panel is drawn from, counted as they end.
//! - [`held`]: what holds the frame rate (the card, the processor, the frame cap).
//! - [`advice`]: what would raise the rate, one sentence from what held it.
//! - [`pace`]: the render size chosen from a run's figures (`upscaler_mode = auto`).
//! - [`session`]: what a session was like, kept for the launcher.

pub mod advice;
pub mod benchmark;
pub mod canvas;
pub mod capsule;
pub mod card;
pub mod detail;
pub mod held;
pub mod kit;
pub mod menu;
pub mod meter;
pub mod pace;
pub mod progress;
pub mod session;
pub mod sheet;
pub mod small;
pub mod threads;
pub mod words;
mod snapshot;

pub use snapshot::{O_CYAN, O_LABEL, O_WHITE, Snapshot};

/// How the player has the panels set (the settings menu's HUD tab), read by the engine and
/// handed in with each [`Snapshot`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// How much larger (or smaller) the panels are drawn than their own size: 0.5 to 2.
    pub scale: f32,
    /// The strength of the panels' ground, 0 to 1.
    pub opacity: f32,
    /// Whether the small panel shows the frame time and the 1 % low after the rate.
    pub small_detail: bool,
}

impl Default for Style {
    /// The settings' own defaults.
    fn default() -> Style {
        Style { scale: 1.0, opacity: 0.5, small_detail: true }
    }
}

/// Premultiplied RGBA bytes as straight-alpha pixels, as the overlay blends them.
pub fn straight(px: &[u8]) -> Vec<[u8; 4]> {
    px.chunks_exact(4)
        .map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else {
                let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
                [un(p[0]), un(p[1]), un(p[2]), a]
            }
        })
        .collect()
}
