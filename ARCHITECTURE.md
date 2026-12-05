# ARCHITECTURE.md

Pulsar's locked architecture. Scope and rationale live in [`PLAN.md`](PLAN.md);
this document is the durable record of the decisions and their shape.

## System overview

```
┌─────────────────────────────────────────────────────────────┐
│ pulsar-app                                                  │
│                                                             │
│  ui/ (HTML/CSS/TS, Vite) ── Tauri IPC ──┐                    │
│                                         ▼                   │
│  tray ◄────────────── Tauri main thread ────────► hotkeys    │
│                                         │        thread     │
│                                         ▼                   │
│  storage (atomic JSON) ◄──── engine host thread ────► windows │
│                              (mpsc + event channel)  adapter │
└─────────────────────────────────────────┬───────────────────┘
                                          │ uses
                                          ▼
┌─────────────────────────────────────────────────────────────┐
│ pulsar-core (no OS, no GUI)                                  │
│  model · scheduler · engine · ports (Clock, InputBackend) · │
│  stats                                                      │
└─────────────────────────────────────────────────────────────┘
```

Dependency rule: `pulsar-app` → `pulsar-core`. Never the reverse.

## Locked decisions

| Area | Decision |
|---|---|
| Platform | Windows 10/11 only in v1 |
| UI | Tauri 2, vanilla TS + Vite, plain CSS with tokens |
| Layout | Cargo workspace: `pulsar-core`, `pulsar-app` |
| Input | `windows` crate directly (`SendInput`, `RegisterHotKey`) |
| Engine | Unified sequence engine: profile = `Vec<Step>` |
| Timing | Absolute deadlines, drift correction, no accumulated sleeps |
| Safety | F6 toggle, Esc stop, atomic flag, < 5 ms stop latency, guaranteed button release |
| Persistence | `%APPDATA%\Pulsar\profiles.json` / `settings.json`, atomic writes |
| Logging | `tracing` to `%APPDATA%\Pulsar\logs` |
| Testing | Virtual clock + fake `InputBackend`; manual checklist for real input |

## Core model

- `Step { position, button, action, delay_before_ms, delay_after_ms }`
- `Position = Cursor | Fixed { x: i32, y: i32 }` (virtual-screen coordinates)
- `ClickAction = Click | DoubleClick | Hold { duration_ms }`
- `RepeatMode = Forever | Cycles(u32) | Duration { ms }`
- `Profile { id, name, steps, repeat, jitter_percent, click_limit }`

Simple mode is a UI projection of a one-step profile, not a second engine.

## Engine invariants

1. A run stops on hotkey, click limit, repeat completion or error.
2. The stop flag is checked before every input event and every 1 ms inside a
   hold.
3. A mouse button is never left pressed: stopping during a hold always sends
   the release first.
4. Deadlines are absolute; lateness does not accumulate. If the engine falls
   more than one full planned delay behind, the anchor resets to `now`
   instead of bursting.
5. Statistics are computed from recorded monotonic timestamps, the same
   source as the graph and the performance benchmark.

## Threading

| Thread | Responsibility |
|---|---|
| Tauri main | windows, tray, IPC |
| Engine host | run loop, input backend, stats (events at ~10 Hz) |
| Hotkey | `RegisterHotKey` message loop, sets the stop flag directly |
| Schedule | waits for a wall-clock start time and the run's stop deadline |

## Platform notes

- Absolute coordinates are normalized to 0..65535 over the virtual screen
  (multi-monitor, negative X).
- DPI awareness: per-monitor v2 (set by tao at startup; verified in its source
  in M2).
- Waiting: `timeBeginPeriod(1)` is held for the duration of each run
  (`HighResolutionTimer`); without it `Sleep` rounds up to ~15.6 ms and both
  pacing and stop latency degrade.
- The HUD is shown with `ShowWindow(SW_SHOWNOACTIVATE)` so it never steals
  focus from the target application.
- The app runs as `asInvoker`; elevated windows need the explicit
  “Relaunch as administrator” path (`ShellExecuteW` with `runas`).
- Single instance: a second launch focuses the running window.

## Deliberate Deviations

Changes that deviate from `PLAN.md` are recorded here with date, reason and
impact.

| # | Date | Deviation | Reason | Impact |
|---|---|---|---|---|
| 1 | 2026-12-05 | `RepeatMode` uses struct variants (`Cycles { count }`, `Duration { ms }`) instead of tuple variants (`Cycles(u32)`) | serde's internally tagged enum (`tag = "mode"`) cannot serialize newtype variants of primitives | JSON is `{"mode":"cycles","count":3}`; semantics unchanged |
| 2 | 2026-12-05 | `engine::run` validates the profile and returns `Result<RunOutcome, ProfileError>`; any delay or hold is capped at 24 h (`MAX_DELAY_MS`) | empty steps under `RepeatMode::Forever` would spin forever; unbounded delays are a footgun | callers must handle `Err` before showing a run as started |
| 3 | 2026-12-05 | The core `SystemClock` is a plain `std::thread::sleep` implementation; high-resolution waiting is a Windows adapter concern behind the `Clock` port | keeps `pulsar-core` OS-free | M2 measures timing and may supply a high-resolution clock from the app |
| 4 | 2026-12-05 | The HUD position is stored in its own `hud.json` instead of inside `settings.json` | keeps the dragged position independent of settings validation and avoids rewriting settings on every run | one extra file in `%APPDATA%\Pulsar` |
