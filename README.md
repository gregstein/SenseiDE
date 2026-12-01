# SenseiDE
[![Github All Releases](https://img.shields.io/github/downloads/gregstein/SenseiDE/total.svg)](https://github.com/gregstein/SenseiDE/releases)
[![GitHub release](https://img.shields.io/github/release/gregstein/SenseiDE/all.svg)](https://github.com/gregstein/SenseiDE/releases)
[![GitHub Release Date](https://img.shields.io/github/release-date-pre/gregstein/SenseiDE.svg)](https://github.com/gregstein/SenseiDE/releases)
[![Support](https://img.shields.io/badge/Donate-PayPal-green.svg)](https://streamlabs.com/gregstein_)
[<img src="https://discordapp.com/api/guilds/452492146100928515/widget.png?style=shield">](https://discordapp.com/invite/jdCgCyx)
[![GitHub stars](https://img.shields.io/github/stars/gregstein/SenseiDE.svg)](https://github.com/gregstein/SenseiDE/stargazers)
[![GitHub forks](https://img.shields.io/github/forks/gregstein/SenseiDE.svg)](https://github.com/gregstein/SenseiDE/network)

**Unleash the performance of Age of Empires II: Definitive Edition.** SenseiDE 3 is a full rewrite in Rust: a small native app (~7 MB, no .NET, no admin needed) that applies measured, reversible tweaks, all of them safe for online play.

<img src="docs/screenshot.png" width="720">

## What it does

- **Clean, flat design:** an indigo navigation column, a seashell page and one vermilion accent for actions. The banner shows the game's own main-menu painting, read from your install at runtime (nothing is bundled).
- **Knows when the game is really closed:** if AoE2 closes but its process stays stuck in memory (which also stops Steam starting it again), the banner says so and offers to end it.
- **Finds your game:** Steam and Xbox app / Microsoft Store installs are detected automatically, or link any folder by hand.
- **Boost:** one-click low-end preset, **Apply all** for every tweak that needs no administrator rights, and individual tweaks grouped by impact (high first). An estimator shows how much less CPU, GPU and memory the game uses with what is on, and what turning on the rest would add; each tweak shows its own saving (measured where we tested it, estimated otherwise). Each one says exactly when to turn it on or what value to pick:
  - frame rate cap (the real `FrameLimit`, measured at 60% less CPU than uncapped)
  - render scale 30–100%
  - UHD sprites off (about −2 GB RAM)
  - anti-aliasing, particles, 3D water, beach waves and post-processing off
  - high-performance GPU, fullscreen optimizations off, high-DPI override
  - Game DVR off and Game Mode on
  - short trees, fog-of-war border off, interface and text smoothing off, main-menu news off
  - highlight glow off, exclusive fullscreen, heavy battle effects (fire, smoke, explosions) off in one click
  - Steam overlay and Xbox Game Bar overlay off, Windows 11 windowed-game optimizations
  - hardware-accelerated GPU scheduling, multimedia scheduler tuned for games, network throttling off
  - while you play: high-performance power plan and priority, background apps calmed, RAM freed at game start, notifications muted (all put back when the game closes)
- **Effects:** hide individual particle effects (fire, smoke, dust and more), or select them all at once. Originals are backed up per game build.
- **Launch:** Play button with the launch switches that still work in current builds (`SKIPINTRO`), and an optional write to Steam's launch options.
- **Mods:** each mod with its thumbnail; search, export to zip, make an offline (local) copy, delete to the Recycle Bin.
- **Benchmark:** one button runs the game's own benchmark (the recorded 8-player battle behind the ranked score): SenseiDE starts the game, clicks through Options > Graphics > Ranked Benchmark Test for you, and saves each score with the change since the last run. For more detail it can also record the game's frame times while a replay plays (average FPS, slowest 1%, CPU, RAM); that part reads Windows' graphics event log, so it asks for administrator rights. Nothing is injected into the game.
- **Slowdowns:** what is using your PC right now (processor, memory and disk per app, Windows services by name instead of "Service Host"), what has kept it busy over time, and what to do about each one: browsers, launchers, cloud sync, chat apps, Windows Update, Defender scans and more. Apps of your own can be closed from the list; Windows parts, security, Steam and the game cannot.
- **Ping:** a "Will you lag in game?" check (ping and stability to your best region, lost packets, Wi-Fi or cable, other traffic on your connection, and whether your PC has room for the game, including the 3 GB of free memory below which AoE2 loads low-detail graphics), plus live ping, jitter and loss to every region AoE2 runs its multiplayer servers in (West Europe, UK West, East US, West US 2, Brazil, Southeast Asia, Korea, India, Australia), and which server to pick in your lobby.
- **Clean up:** frees the space taken by crash dumps, crash reports, old logs and old replays, with a button to open each folder. Everything goes to the Recycle Bin.
- **Backup:** saves your hotkeys, game options, campaign progress and mod list (optionally saved games, replays and local mods) to one zip. Restore it after a reinstall, or import it on another PC; your current setup is backed up first, so a restore can be undone.
- **Hotkeys & Options:** switch or import hotkey profiles, and edit zoom, health bars, delete warnings and other options without corrupting the profile files.
- **Undo history:** every change is journaled first. Undo any single change, or everything at once.

Nothing touches the game program or its `.dat`, so SenseiDE never causes version differences or desyncs. The measurements behind each tweak are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## Build

Requires Rust (stable, MSVC toolchain) on Windows 10/11.

```powershell
cargo build --release -p senseide-app
.\target\release\senseide.exe            # live
.\target\release\senseide.exe --demo     # mock data, changes nothing
```

`crates/core` is the engine (detection, journal, tweaks, profile files, mods, play-session watcher) with unit tests (`cargo test -p sensei-core`). `crates/app` is the UI. The original C# app (v2.1) is kept in `legacy/`.

## Support

Show Love❤️? 
[![Donate to project](https://i.imgur.com/MLApSEv.png)](https://streamlabs.com/gregstein_)

Donators can request any features in the scoop of the project and will be added to the Hall of Fame of Sensei DE.

## Privacy & Copyright Infringement

- Sensei DE is neither affiliated with Microsoft nor uses any assets from Age of Empires 2 DE. 
- Sensei DE is neither responsible for any illegal usage nor provide support to pirated game copies.
- Sensei DE is completely free and do not exchange or share anything about you or your computer (ZERO Data Collection)


