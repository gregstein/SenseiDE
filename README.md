# SenseiDE
[![Github All Releases](https://img.shields.io/github/downloads/gregstein/SenseiDE/total.svg)](https://github.com/gregstein/SenseiDE/releases)
[![GitHub release](https://img.shields.io/github/release/gregstein/SenseiDE/all.svg)](https://github.com/gregstein/SenseiDE/releases)
[![GitHub Release Date](https://img.shields.io/github/release-date-pre/gregstein/SenseiDE.svg)](https://github.com/gregstein/SenseiDE/releases)
[![Support](https://img.shields.io/badge/Donate-PayPal-green.svg)](https://streamlabs.com/gregstein_)
[<img src="https://discordapp.com/api/guilds/452492146100928515/widget.png?style=shield">](https://discordapp.com/invite/jdCgCyx)
[![GitHub stars](https://img.shields.io/github/stars/gregstein/SenseiDE.svg)](https://github.com/gregstein/SenseiDE/stargazers)

**Make Age of Empires II: Definitive Edition run smoother.** A small native app
(~9 MB, no .NET, no admin) that applies measured, reversible tweaks — all safe
for online play. Nothing touches the game program or its `.dat` files, so it
never causes version mismatches or desyncs.

<img src="docs/screenshot.png" width="720">

## Features

- **Boost** — one-click low-end preset, or pick tweaks one by one (sorted
  high-impact first). Frame cap, render scale, UHD sprites, anti-aliasing,
  particles, water, overlays, GPU scheduling, power plan and more. A live
  estimator shows the CPU, GPU and RAM you save. On a hard drive, Faster game
  start loads the game's startup files in advance so it starts about twice as fast.
- **Benchmark** — runs the game's own 8-player benchmark and saves each score,
  so you can measure a change instead of guessing.
- **Effects** — hide individual particle effects (fire, smoke, dust). Originals
  backed up per game build.
- **Slowdowns** — see what else is using your PC right now and over time, and
  close it from the list.
- **Ping** — "will you lag?" check plus live ping, jitter and loss to every AoE2
  multiplayer region, so you know which server to pick.
- **Launch / Mods / Hotkeys / Clean up / Backup** — play with working switches,
  manage mods, edit options safely, clear crash dumps and old logs, and back up
  your whole setup to one zip.
- **Undo** — every change is journaled first. Undo one, or all.

Finds Steam and Xbox/Microsoft Store installs automatically. The measurements
behind each tweak are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

<p>
<img src="docs/shots/benchmark.png" width="340">
<img src="docs/shots/slowdowns.png" width="340">
</p>

## Build

Requires Rust (stable, MSVC) on Windows 10/11.

```powershell
cargo build --release -p senseide-app
.\target\release\senseide.exe            # live
.\target\release\senseide.exe --demo     # mock data, changes nothing
```

`crates/core` is the engine (unit tests: `cargo test -p sensei-core`),
`crates/app` is the UI. The original C# app (v2.1) is in `legacy/`.
The release binary is self-signed.

## Support

Show some love ❤️ — [donate](https://streamlabs.com/gregstein_). Donators can
request features within the project's scope and join the Hall of Fame.

## Privacy

- Not affiliated with Microsoft; uses no Age of Empires II: DE assets.
- No support for pirated copies.
- Free, with zero data collection — nothing about you or your PC is shared.
