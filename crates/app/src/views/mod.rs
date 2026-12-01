//! One file per page; each adds a `render_*` method to [`crate::app::SenseiApp`].

mod backup;
pub mod bench;
mod ping;
mod slowdowns;
mod cleanup;
mod boost;
mod effects;
mod history;
mod launch;
mod mods;
mod options;
mod settings;
