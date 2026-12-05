# Pulsar

**Pulsar** is a fast, safe, good-looking auto clicker for Windows 10/11,
written in Rust and shipped as a single portable executable. It covers the
usual click-automation features of OP Auto Clicker and adds profiles,
multi-point sequences, a scheduler, jitter, a compact HUD and live CPS
statistics.

- Version: 0.1.0
- License: MIT
- Platform: Windows 10/11 (x64)
- Repository: <https://github.com/zuroking/Pulsar>

## Features

- Click intervals from 1 ms to 24 h, optional stop after N clicks.
- Left / middle / right button, single / double / hold actions.
- Cursor position or fixed X/Y (including negative coordinates on multi-monitor
  setups), with a 3-second "Pick" capture.
- Global hotkeys: F6 start/stop, Esc emergency stop. Both are rebindable with
  conflict detection.
- Profiles with atomic persistence in `%APPDATA%\Pulsar\profiles.json`.
- Sequence mode: reorderable steps, each with its own position, button, action
  and delays; per-profile repeat mode, jitter and click limit.
- Scheduler: start at HH:MM, optional stop after a duration.
- Tray icon, minimize to tray, always-on-top, autostart with Windows.
- Compact draggable HUD (always on top, does not steal focus) with a Stop
  button; its position is remembered between runs.
- Live CPS graph and session statistics; RU/EN interface; light and dark themes.
- "Relaunch as administrator" for clicking into elevated windows.

Both themes and both languages are supported:

| Simple mode (dark, RU) | Sequence editor (dark, RU) |
|---|---|
| ![Simple mode](docs/screenshots/simple-dark-ru.png) | ![Sequence editor](docs/screenshots/sequence-dark-ru.png) |

Light theme in English:

![Pulsar light theme](docs/screenshots/simple-light-en.png)

## Install

No installer is needed. Download `pulsar-app.exe` from the releases page and
run it. WebView2 is required; it ships with Windows 10/11.

To build from source you need Rust 1.100+, Node 22+ and the Tauri 2 CLI:

```powershell
npm --prefix crates/pulsar-app/ui install
cargo tauri build --no-bundle   # from crates/pulsar-app
```

## Usage notes

1. Pick an interval, a button and an action on the **Simple** tab. The live
   CPS readout accounts for hold duration.
2. Press **START** or F6. Press **STOP**, F6 or Esc to stop. Esc is registered
   only while a run is active.
3. To automate several coordinates, open **Sequence**, add steps and use
   **Pick** to capture each position. Start and Save use the active tab.
4. Save profiles with the **Save** button, then switch between them with the
   dropdown. Settings are in the **Settings** tab.

## FAQ

**Does not click into Task Manager / an elevated app.** Windows isolates
elevated windows. Use *Relaunch as administrator* in Settings.

**Faster intervals do not increase the click rate.** Hold actions take time:
the effective rate is `1000 / (interval + hold_duration)` CPS. Use a single
click for maximum speed. Games that sample input once per frame also cap the
observable rate; Pulsar still emits every scheduled event.

**Where are my settings?** `%APPDATA%\Pulsar\` contains `settings.json`,
`profiles.json`, `hud.json` and daily logs under `logs\`.

**Does it work on Linux or macOS?** Not in v1. Windows-only by design.

## Current limitations

- No macro recording, overlay dragging or keyboard steps (planned for v2).
- No installer or auto-update in v1.
- Clicking into elevated windows requires running Pulsar as administrator.
- No transactions or rollback: a partial multi-step run simply stops.

## Documentation

- [`PLAN.md`](PLAN.md) — agreed scope, architecture and milestones
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — locked decisions and deviations
- [`DESIGN.md`](DESIGN.md) — design system
- [`AGENTS.md`](AGENTS.md) — rules for coding agents

## License

MIT. See [`LICENSE`](LICENSE).
