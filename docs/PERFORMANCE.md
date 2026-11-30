# What actually makes AoE2:DE faster

Measured on build **101.103.57257.0** with repeated A/B runs on one PC (6 threads, NVIDIA GPU,
123 Hz display). The PC was in use during testing, so read the numbers as rough deltas, not lab
results.

## Why there is no patch to the game program

- `AoE2DE_s.exe` is Microsoft-signed and protected against modification.
- A patched exe would be undone by Steam "Verify files", and any change to game logic would
  cause desyncs. **SenseiDE never modifies the exe or the `.dat`.**

## Launch switches: almost all are ignored by current builds

- Most launch switches that circulate in old guides do nothing in retail builds:
  `NOVSYNC`, `NOTERRAINSOUND`, `NOFOOTPRINTS`, `FORCE_SINGLE_UPDATE_PER_RENDER`, `SKIPSYNCSAVE`,
  `NORECORDING`, `WINDOW` and `RUN_PERFORMANCE_TRACKER` are all ignored.
- Switches are bare, case-sensitive words (`SKIPINTRO`), with no `-` or `/`.
- The only one that helps and changes nothing else is **`SKIPINTRO`**.
- `NO_FPS_THROTTLE` works but *removes* the frame limiter, which is the opposite of what low-end
  PCs need.

## What measurably helps

| Change | Effect measured | Notes |
|---|---|---|
| Frame cap (`FrameLimit` 60–120) | CPU 1.56 → 0.60 cores, main thread 0.88 → 0.25 core; GPU −60% | The real limiter. `Fps Max v4.8`, which older tools set, has no effect. |
| UHD sprites off (`Graphics 2x`=0) | −2.0 GB private memory, −1.0 GB working set | Biggest win on 8 GB PCs. |
| Render scale 50 / 70 | GPU −22% / −12% | Helps only when the GPU is the limit. |
| Anti-aliasing off | GPU −18% | |
| Particles + 3D water off | GPU about −14% | |
| High process priority | no measurable change | Kept as an option, marked low impact. |

- The game loop is effectively **single-threaded**: one thread runs at about 0.9 core while the
  job workers mostly idle. A frame cap frees that thread for the simulation, which is where
  8-player lag comes from.
- The game picks **low-quality sprites by itself** when free RAM is under 3 GB at load time. No
  setting controls this.
- The game clamps every graphics setting to a min/max. "Cool Destructions" is pinned to 1, so
  turning it off does nothing, and SenseiDE doesn't offer it.

## Safety

- Every SenseiDE tweak is either a client-local render setting (each player chooses these, so no
  version difference) or a Windows setting.
- Each change is journaled in `%APPDATA%\SenseiDE` and can be undone on its own or all at once.
