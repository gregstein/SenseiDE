//! The contract every tweak implements. The UI renders one row per tweak from [`TweakInfo`]
//! and calls `state` / `apply` / `revert`.

use crate::{GameInstall, Journal};
use serde::{Deserialize, Serialize};

/// Stable id, used as the journal key and in settings. Never rename one that shipped.
pub type TweakId = &'static str;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    /// In-game graphics values (registry) and render scale.
    Graphics,
    /// Windows-side: GPU preference, compat layers, power plan, priority, Game DVR...
    System,
    /// Files in the install: intro movies, splash, particle atlases, menu assets.
    Assets,
    /// Command-line switches passed to the game.
    Launch,
    /// Quality-of-life options in AdditionalOptions.aop (not performance).
    Gameplay,
}

/// What a tweak can affect. Only `RenderOnly` and `SystemOnly` are offered for online play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Safety {
    /// Changes what is drawn/heard only. Same simulation, no version difference.
    RenderOnly,
    /// Changes Windows, not the game.
    SystemOnly,
    /// Not proven safe for multiplayer: shown only in single-player/advanced views.
    OfflineOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TweakState {
    Off,
    On,
    /// A value tweak (render scale, priority class...) currently set to this value.
    Value(i64),
    /// Partly applied (e.g. 3 of 5 files). The UI shows it as "On" with a warning.
    Partial(String),
    /// Cannot run here (game missing, needs admin, unsupported build...). Reason for the UI.
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub struct TweakInfo {
    pub id: TweakId,
    pub title: &'static str,
    /// One line, plain words: what it does and why it helps.
    pub summary: &'static str,
    pub category: Category,
    pub safety: Safety,
    /// Phosphor icon name served by the app (see crates/app/assets/icons).
    pub icon: &'static str,
    /// Requires elevation (HKLM, power plans). The app relaunches elevated only for these.
    pub needs_admin: bool,
    /// For value tweaks: (min, max, step, default). `None` means an on/off toggle.
    pub range: Option<(i64, i64, i64, i64)>,
    /// Rough expected impact shown as a badge ("High", "Medium", "Low"), until measured.
    pub impact: &'static str,
}

pub trait Tweak: Send + Sync {
    fn info(&self) -> TweakInfo;
    fn state(&self, game: &GameInstall) -> TweakState;
    /// Turn on (or set `value` for value tweaks). Must journal anything it overwrites first.
    fn apply(&self, game: &GameInstall, journal: &mut Journal, value: Option<i64>) -> anyhow::Result<()>;
    /// Restore exactly what the journal recorded for this tweak.
    fn revert(&self, game: &GameInstall, journal: &mut Journal) -> anyhow::Result<()>;
    /// True when [`Tweak::reset`] knows the default to put back.
    fn can_reset(&self) -> bool {
        false
    }
    /// Turn off a tweak that is on although SenseiDE never turned it on (nothing journaled), by
    /// writing the game's or Windows' default. Not journaled: turning it on again journals as usual.
    fn reset(&self, _game: &GameInstall, _journal: &Journal) -> anyhow::Result<()> {
        anyhow::bail!("SenseiDE does not know this setting's default, so it cannot turn it off.")
    }
}
