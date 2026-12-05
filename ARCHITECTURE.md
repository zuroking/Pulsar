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

## Platform notes

- Absolute coordinates are normalized to 0..65535 over the virtual screen
  (multi-monitor, negative X).
- DPI awareness: per-monitor v2.
- The app runs as `asInvoker`; elevated windows need the explicit
  “Relaunch as administrator” path (`ShellExecuteW` with `runas`).
- Single instance: a second launch focuses the running window.

## Deliberate Deviations

Changes that deviate from `PLAN.md` are recorded here with date, reason and
impact. Empty until the first deviation.

| # | Date | Deviation | Reason | Impact |
|---|---|---|---|---|
