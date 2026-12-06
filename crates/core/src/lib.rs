//! SenseiDE engine. The UI only talks to this crate.
//!
//! Every change SenseiDE makes to the PC or the game goes through a [`tweak::Tweak`] and is
//! recorded in the [`journal::Journal`] first (old registry value / original file backed up),
//! so each tweak can be undone on its own and "Undo everything" restores the exact prior state.
//!
//! Hard rule: nothing here may change simulation (the `.dat`, AI, pathing, LOS, game speed),
//! so a tuned client never causes "version differences" or desyncs in multiplayer.

pub mod game;      // locate the install, the profile folder, the game build
pub mod journal;   // backups + undo log in %APPDATA%\SenseiDE
pub mod reg;       // small HKCU/HKLM helpers (read, write, delete, snapshot)
pub mod tweak;     // the Tweak trait, ids, states, categories
pub mod tweaks;    // every concrete tweak, and `all()`
pub mod launch;    // game launch switches (verified to work) and Steam LaunchOptions
pub mod effects;   // particle atlases: list, disable, restore (per game build)
pub mod profile;   // Player.nfp / AdditionalOptions.aop (raw DEFLATE) + hotkey profiles
pub mod mods;      // subscribed/local mods: list, export zip, delete to Recycle Bin
pub mod cleanup;   // crash dumps, old logs and replays the game leaves behind (to the Recycle Bin)
pub mod backup;    // profile backups: hotkeys, options, campaign progress, mod list (zip, restore)
pub mod savings;   // rough CPU, GPU and memory savings per tweak, for the Boost estimator
pub mod usage;     // what slows the PC: per-app CPU/memory/disk, services by name, tracked over time
pub mod ping;      // live ping to the Azure regions AoE2 servers run in
pub mod bench;     // frame-time capture of the running game (ETW DXGI presents) + saved runs
pub mod gamebench; // the game's own benchmark replay, run for you; its score from the registry
pub mod preload; // faster game start: the startup files read in order, so Windows caches them
pub mod watcher;   // "game session" mode: priority/power plan while AoE2DE runs
pub mod settings;  // %APPDATA%\SenseiDE\settings.json (switches, game path, theme, watcher)
pub mod util;      // atomic writes, hashing, app folder
pub mod vdf;       // Valve KeyValues text format (libraryfolders.vdf, localconfig.vdf)

pub use game::GameInstall;
pub use journal::Journal;
pub use settings::Settings;
pub use tweak::{Category, Safety, Tweak, TweakId, TweakInfo, TweakState};

/// True when SenseiDE runs elevated (needed for `needs_admin` tweaks).
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenElevation, (&mut e as *mut TOKEN_ELEVATION).cast(), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        CloseHandle(token);
        ok != 0 && e.TokenIsElevated != 0
    }
}
