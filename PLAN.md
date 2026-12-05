# PLAN.md

**Pulsar** — open-source Windows auto clicker built with Rust + Tauri 2.

- Status: agreed, ready for implementation
- Date: 2026-12-05
- Source: grill-me decision session (4 rounds), this conversation
- Repo state at agreement time: empty project folder, no git, no code
- Environment verified: rustc 1.100.0 / cargo 1.100.0 installed; Windows

---

## 1. Product summary

Pulsar is a real, open-source product for other people: a fast, safe, good-looking auto clicker for Windows that competes with closed analogs (OP Auto Clicker 3.0 and similar) on feature parity plus a modern UX.

Primary scenarios:

1. **Gaming** — fast click bursts, high CPS, optional random jitter.
2. **Routine office work** — a click every N minutes, scheduled start, long intervals.

UI languages: RU/EN switchable. Code, identifiers, comments, commit messages and documents: English. Chat with the owner: Russian.

App identity:

| Field | Value |
|---|---|
| Product name | Pulsar |
| Version (v1) | 0.1.0 |
| Tauri identifier | `com.zuroking.pulsar` |
| License | MIT |
| Platform | Windows 10/11 (x64), WebView2 required (ships with Win10/11) |

---

## 2. Scope

### 2.1 v1 scope (all of it)

Parity with OP Auto Clicker:

- click interval (1 ms … 24 h)
- click limit (stop after N clicks)
- mouse button: left / right / middle
- click type: single / double / hold
- global hotkey start/stop
- cursor position: current position or fixed X/Y (with capture)

Differentiators:

- profiles / presets persisted to disk
- hotkey rebinding with conflict detection
- tray icon + minimize to tray
- always-on-top toggle
- jitter ±% on delays
- hold duration (ms)
- scheduler: start at HH:MM, stop after duration
- “Relaunch as administrator” (clicks into elevated windows)
- autostart with Windows (toggle)
- compact always-on-top HUD while running
- multi-point sequences (A → B → C with per-step delays)
- live CPS graph + session statistics

### 2.2 Out of scope for v1 (v2 backlog)

- dragging points on an overlay
- session history persisted to disk
- installer / auto-update
- cross-platform (Linux/macOS)
- macro recording
- in-game overlay (requires hooking)
- keyboard macro steps (only mouse clicks in v1)

---

## 3. Locked decisions

| # | Decision | Choice | Why |
|---|---|---|---|
| D1 | Platform | Windows-only for v1 | OP Auto Clicker is Windows; input simulation is OS-specific; cross-platform stays possible via ports later |
| D2 | UI stack | Tauri 2 + vanilla TS + Vite + plain CSS with tokens | Highest design ceiling; the small app does not justify a frontend framework |
| D3 | Repo layout | Cargo workspace: `pulsar-core` + `pulsar-app` | Clean core without GUI/OS deps, testable in isolation |
| D4 | Input layer | `windows` crate 0.101 directly (`SendInput`, `RegisterHotKey`), no `enigo` | Owner's no-high-level-wrapper principle; `unsafe` isolated in one adapter |
| D5 | Engine model | Unified sequence engine: a profile is `Vec<Step>`; simple mode is a one-step sequence | One scheduler, one data model, no duplicated engines |
| D6 | Timing | Absolute-deadline scheduler with drift correction, not accumulating `sleep` | Accuracy at high CPS and over long intervals |
| D7 | Safety | F6 start/stop, Esc emergency stop (rebindable), atomic stop flag checked every iteration, stop latency < 5 ms, optional click limit, no corner failsafe | A clicker that cannot be stopped instantly is a bug |
| D8 | Testing | Virtual clock + fake `InputBackend` for core; manual checklist for real input; no flaky sleep-based tests | Deterministic, fast, honest |
| D9 | Performance bar | 100 CPS with < 1% interval error over 60 s; 1000 CPS as stretch; 1-hour interval ±10 ms; CPU < 1% idle, < 3% at 100 CPS | Measurable acceptance, not adjectives |
| D10 | Design | Dark theme default + light option; red = stop/danger semantics only; neutral light “Start” button; one red accent scale of 10 shades used in graph/active elements/header; bundled Inter Variable + JetBrains Mono | Red must stay an alarm signal; fonts guarantee the same look on every machine |
| D11 | Persistence | Profiles in `%APPDATA%\Pulsar\profiles.json`, settings in `settings.json`, atomic writes (temp + rename) | No half-written config after a crash |
| D12 | Logging | `tracing` + file logs in `%APPDATA%\Pulsar\logs` | Diagnosable field issues |
| D13 | Instance model | Single instance (second launch focuses the running app) | Two engines clicking at once is a footgun |
| D14 | Toolchain | Rust edition 2024, rust-version 1.100, MIT, portable `.exe` via GitHub Releases | Matches installed toolchain and owner conventions |
| D15 | Agent instructions | `AGENTS.md` is the single source of truth; other tool files are short pointers | 11 copies of rules drift (already happened with model matrix in `brain/`) |

---

## 4. Architecture

### 4.1 Layers and crates

```
pulsar-app (UI + adapters)
  ├── Tauri commands / events
  ├── engine host thread
  ├── hotkey thread
  ├── tray
  ├── storage (atomic JSON)
  ├── platform/windows.rs (SendInput, RegisterHotKey, ShellExecuteW, ...)
  └── ui/ (HTML/CSS/TS via Vite)

pulsar-core (domain, no OS, no GUI)
  ├── model (Step, Profile, ClickType, MouseButton, RepeatMode, Position)
  ├── scheduler (deadline-based plan)
  ├── engine (run loop, stop flag, repeat modes, click limit, jitter)
  ├── ports (InputBackend, Clock)
  └── stats (interval samples, rolling window, aggregates)
```

Dependency rule: `pulsar-app` depends on `pulsar-core`, never the reverse. `pulsar-core` has no Windows-specific types.

### 4.2 Data model (core)

```rust
pub enum MouseButton { Left, Right, Middle }

pub enum Position {
    Cursor,                       // click wherever the cursor is
    Fixed { x: i32, y: i32 },      // virtual-screen coordinates, negative X allowed
}

pub enum ClickAction {
    Click,
    DoubleClick,
    Hold { duration_ms: u64 },
}

pub struct Step {
    pub position: Position,
    pub button: MouseButton,
    pub action: ClickAction,
    pub delay_before_ms: u64,      // wait before executing this step
    pub delay_after_ms: u64,       // extra wait after this step
}

pub enum RepeatMode {
    Forever,
    Cycles(u32),
    Duration { ms: u64 },
}

pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub steps: Vec<Step>,
    pub repeat: RepeatMode,
    pub jitter_percent: u8,        // 0..=100, applied to every delay independently
    pub click_limit: Option<u64>,  // total clicks across the whole run
}
```

Simple mode is a UI projection, not a separate model: one `Step` with `delay_before_ms = interval`, `delay_after_ms = 0`, `RepeatMode::Forever`, plus the form fields.

Semantics:

- Effective gap between two clicks in a loop: `delay_after[i] + delay_before[i+1]`.
- Jitter: each delay `d` becomes uniform in `[d·(1−j), d·(1+j)]`, clamped to ≥ 0.
- `click_limit` counts clicks (down/up pairs) and stops the whole run regardless of `RepeatMode`.
- A run stops on: hotkey, click limit, repeat completion, or engine error.

### 4.3 Scheduler and timing

- Deadlines are absolute: `next = previous_deadline + planned_delay`; lateness never accumulates.
- If the engine is late by more than one full planned delay (e.g. the system stalled), the anchor resets to `now` to avoid a burst storm.
- Waits use a high-resolution timer path (waitable timer / `timeBeginPeriod(1)` fallback if needed); the exact mechanism is chosen and measured in M2.
- The stop flag (`Arc<AtomicBool>`) is checked before every input event and every 1 ms inside a hold.
- Guarantee: if stopped during a hold, the engine sends `button_up` before exiting. No stuck button.
- Stats record monotonic timestamps of every click; intervals, min/max, mean and drift are computed from them (same source as the graph and the benchmark).

### 4.4 Threading model

| Thread | Owns | Talks via |
|---|---|---|
| UI (Tauri main, WebView) | windows, tray, frontend | Tauri commands / events |
| Engine host | `CoreEngine`, `InputBackend` | mpsc commands in; events out (stats at ~10 Hz) |
| Hotkey | `RegisterHotKey` message loop | sends commands; sets the stop flag directly |

Commands: `Start(Profile)`, `Stop`, `UpdateStatus`. Events: `Started`, `Stats(Tick)`, `Stopped { reason }`, `Error`.

### 4.3 Windows integration details

- Clicks: `SendInput` with `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE` normalized to 0..65535 over the **virtual screen** (multi-monitor, negative coordinates), then button down/up; for `Position::Cursor` the move event is omitted.
- Double click: two down/up pairs within the system double-click time.
- DPI awareness: per-monitor v2 (verify in M2; set explicitly in the manifest if Tauri does not).
- Hotkeys: `RegisterHotKey` on a dedicated thread with a message loop; default F6 (toggle), Esc (stop). Esc requires no modifier and works while a game has focus.
- Elevation: app runs as `asInvoker`; “Relaunch as administrator” uses `ShellExecuteW` with `runas`. Clicks into elevated windows fail silently at the OS level, so the UI shows a hint when the user enables the admin feature or when a click error is detected.
- Autostart: `tauri-plugin-autostart`, toggle in settings.
- Single instance: `tauri-plugin-single-instance`.

### 4.4 Persistence, logging, i18n

- `%APPDATA%\Pulsar\profiles.json`, `%APPDATA%\Pulsar\settings.json`; write to a temp file in the same directory, then rename.
- Settings: theme, language, hotkeys, always-on-top, autostart, last profile, HUD position.
- Logs: `%APPDATA%\Pulsar\logs\pulsar.log` (rolling), levels via `tracing-subscriber`; UI errors surfaced as toasts and logged.
- i18n: `ui/src/i18n/{en,ru}.json`, one typed `t()` helper; language follows the OS locale on first launch, then persists.

---

## 5. UI and design system

### 5.1 Main window

```
┌────────────────────────────────────────────────────┐
│ Pulsar                         [profile ▾]  [gear] │
│ [ Simple | Sequence ]                              │
│                                                    │
│ Interval [ 100 ] ms        ≈ 10.0 CPS               │
│ Button  (L) (M) (R)   Type  (click ▾)               │
│ Position  (•) cursor   ( ) fixed  X [  ] Y [  ] [⌖] │
│ Repeat  (•) forever  ( ) N [  ]  ( ) duration [  ]  │
│ Jitter  ±[ 0 ]%          Limit  [ ∞ ]               │
│                                                    │
│ [            START            ]   [   STOP   ]      │
│                                                    │
│ clicks: 12 345   CPS: 98.7   min/max: 9.9/10.2 ms   │
│ ── CPS graph (60 s) ──────────────────────────────  │
│ F6 start/stop · Esc stop                           │
└────────────────────────────────────────────────────┘
```

Sequence mode replaces the interval row with the step list: add / duplicate / delete / reorder, per-step position (capture or manual), button, action, delay before/after.

### 5.2 HUD

Compact always-on-top window, draggable anywhere, remembers position, visible only while running:

```
[ ● RUNNING  12 345 clicks · 98.7 CPS ]  [ STOP ]
```

Not click-through (the Stop button must be clickable). Not an in-game overlay.

### 5.3 Design system (DESIGN.md)

- Themes: dark (default), light (option).
- Red (`50…900`, 10 shades) is reserved for stop/danger semantics; it is also the brand accent in the graph, active toggles and the header. Exact shades are finalized in the M5 design mock.
- “Start” is a neutral light filled button with dark text; “Stop” is the red filled button.
- Typography: Inter Variable (UI), JetBrains Mono (numbers: interval, CPS, coordinates), bundled with the app.
- Tokens: spacing on a 4 px scale, radii, shadows, motion 120–200 ms ease-out; components (button, input, segmented control, toggle, graph, toast) specified in `DESIGN.md`.
- The exact look is settled by a quick mock shown to the owner, approved in one pass before the M5 polish.

---

## 6. Repository layout

```
Pulsar/
├─ AGENTS.md                     # single source of truth
├─ AGENTS.override.md            # local only, gitignored
├─ CLAUDE.md                     # pointer
├─ GEMINI.md                     # pointer
├─ .windsurfrules                # pointer
├─ .clinerules                   # pointer
├─ .cursor/rules/00-project.mdc   # pointer
├─ .github/
│  ├─ copilot-instructions.md    # pointer
│  └─ workflows/ci.yml
├─ ARCHITECTURE.md
├─ DESIGN.md
├─ PLAN.md
├─ README.md
├─ LICENSE
├─ .gitignore
├─ Cargo.toml                    # workspace
├─ crates/
│  ├─ pulsar-core/
│  │  ├─ Cargo.toml
│  │  ├─ src/{lib.rs, model.rs, engine.rs, scheduler.rs, ports.rs, clock.rs, stats.rs}
│  │  └─ tests/{engine.rs, scheduler.rs, model.rs}
│  └─ pulsar-app/
│     ├─ Cargo.toml
│     ├─ build.rs
│     ├─ tauri.conf.json
│     ├─ icons/
│     ├─ src/{main.rs, ipc.rs, engine_host.rs, hotkeys.rs, tray.rs, storage.rs, settings.rs, error.rs}
│     ├─ src/platform/windows.rs
│     └─ ui/
│        ├─ package.json, vite.config.ts, tsconfig.json
│        ├─ index.html, hud.html
│        └─ src/{main.ts, hud.ts, store.ts, api.ts, i18n/, views/, components/, styles/}
```

Provisional dependencies (resolved in M0/M1):

- core: `serde`, `serde_json`, `thiserror`, `rand`, `uuid`
- app: `tauri` 2, `tauri-plugin-single-instance`, `tauri-plugin-autostart`, `windows` 0.101 (Win32_UI_Input_KeyboardAndMouse, Win32_UI_WindowsAndMessaging, Win32_Foundation, Win32_UI_Shell, Win32_System_LibraryLoader), `tracing`, `tracing-subscriber`, `tracing-appender`, `thiserror`
- ui: `vite`, `typescript`, `@tauri-apps/api` (no framework)

---

## 7. Agent instruction files

`AGENTS.md` is the only file with real rules. It contains: project overview, repo layout, commands (`cargo fmt/clippy/test`, `npm run build/dev`, `cargo tauri dev/build`), architecture rules (dependency direction, where `unsafe` may live), code rules, testing rules, documentation rules, and the workflow protocol.

Pointers (3–5 lines each, nothing that can drift): `CLAUDE.md`, `GEMINI.md`, `.cursor/rules/00-project.mdc`, `.github/copilot-instructions.md`, `.windsurfrules`, `.clinerules`.

- `AGENTS.override.md` — local temporary overrides, listed in `.gitignore`.
- `.cursorrules` — not created (deprecated format).
- `SKILL.md` — deferred until a real project skill exists.
- `DESIGN.md` — a real document, owned by the design system section.

Workflow protocol recorded in `AGENTS.md`: `ARCHITECTURE.md` with locked decisions → grill → implementation → raw `cargo test` output pasted in chat → code review → docs.

---

## 8. Testing and quality gates

### 8.1 Core unit tests (virtual clock, no sleeps)

- interval accuracy: N steps at 7 ms produce exact virtual timestamps
- drift: 10 000 steps, cumulative error is zero in virtual time
- jitter: for j = 0…100, every delay stays inside `[d·(1−j), d·(1+j)]`
- repeat modes: Forever, Cycles, Duration
- click limit stops the run across cycles
- stop flag: set mid-run → no further input events; latency counted in virtual ticks < 5 ms
- sequence order: positions recorded in A → B → C order
- hold + stop: always a `down`/`up` pair, never an orphan `down`
- profile serde round-trip and validation (empty steps, zero delays)

### 8.2 App-level tests

- fake backend + real clock: one short smoke run with tolerant bounds
- storage: atomic save/load, corrupted JSON file → error, not a panic

### 8.3 Manual checklist (Windows, pasted raw in chat when done)

1. Notepad: 10 CPS, 100 clicks
2. Esc stops instantly, no stuck button
3. Hold 500 ms
4. Right / middle / double click in Paint
5. Fixed position on a second monitor with negative coordinates
6. DPI 125% and 150%
7. Elevated window (Task Manager) without admin → hint; after relaunch as admin → works
8. HUD drag + position persists after restart
9. 3-step sequence A → B → C
10. Scheduler: start at HH:MM, stop after duration
11. Hotkey conflict detection
12. RU/EN switch + persistence after restart
13. Autostart toggle
14. 100 CPS for 60 s → performance numbers

### 8.4 Quality gates

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- `npm run build` (tsc + vite)
- No stubs: no `todo!()`, `unimplemented!()`, no placeholder functions
- No `unwrap`/`expect` in production paths (tests may use them); errors via `thiserror`, surfaced in the UI
- `unsafe` only in `platform/windows.rs`, every block with a `// SAFETY:` comment

---

## 9. CI

`.github/workflows/ci.yml`, runs on push/PR (the repo has no remote yet; CI starts working once pushed):

- `rust` job on `windows-latest`: toolchain 1.100, cache, `fmt --check`, `clippy -D warnings`, `cargo test --workspace`
- `ui` job on `windows-latest`: Node 22, `npm ci`, `npm run build`

---

## 10. Milestones

### M0 — Scaffold

- `git init`, `.gitignore` (Rust, Node, Tauri `target/`, `dist/`)
- `LICENSE` (MIT), `README.md` skeleton
- Cargo workspace, edition 2024, `rust-version = "1.100"`, resolver 3
- `pulsar-core` skeleton, `pulsar-app` Tauri 2 skeleton, Vite + TS frontend
- `PLAN.md`, `ARCHITECTURE.md` (derived from this plan, with a “Deliberate Deviations” section), `DESIGN.md` skeleton, `AGENTS.md` + pointer files
- CI workflow

Acceptance: `fmt`/`clippy`/`test` pass, `npm run build` passes, `cargo tauri dev` opens an empty window, first commit made.

### M1 — Core engine (pure, tested)

- model, ports (`Clock`, `InputBackend`), `SystemClock`, `VirtualClock`, `RecordingBackend`
- scheduler with drift correction
- engine run loop: start/stop, atomic flag, repeat modes, click limit, jitter
- stats collector (intervals, rolling 60 s window, aggregates)
- the §8.1 test suite

Acceptance: all core tests green on the virtual clock, no sleeps in unit tests, clippy clean.

### M2 — Windows adapter + simple UI

- `platform/windows.rs`: SendInput (absolute virtual-screen coordinates, L/M/R, double, hold), DPI awareness check
- hotkey thread: RegisterHotKey F6/Esc
- Tauri commands: `start`, `stop`, `get_status`, `capture_cursor_position`
- simple mode UI (interval/CPS, button, type, limit, position + 3 s capture)
- basic HUD window, tray icon
- manual checklist items 1–4

Acceptance: real clicks fire at the requested interval; Esc stops within 5 ms (measured); no stuck button after a forced stop.

### M3 — Profiles, hotkeys, scheduler, autostart, admin

- profile CRUD + atomic persistence
- settings persistence
- hotkey rebinding UI with conflict detection
- scheduler: start at HH:MM (next occurrence), stop after duration
- admin relaunch + UI hint
- autostart toggle, always-on-top toggle
- i18n RU/EN, single instance

Acceptance: profiles and settings survive a restart; both languages work; a scheduled run starts and stops on time (±1 s for HH:MM start is acceptable; duration stop is engine-accurate).

### M4 — Sequences, full HUD, graph

- sequence editor (step list with all fields, capture/manual positions)
- engine executes multi-step profiles end to end
- HUD: drag, persisted position, count/CPS/Stop, visible only while running
- CPS graph (60 s canvas) + session stats panel

Acceptance: a 3-step sequence loops with correct coordinates on a multi-monitor setup (including negative X); the graph matches the computed stats.

### M5 — Design polish, docs, release

- design mock review → final tokens and UI pass per `DESIGN.md`
- light theme
- README (features, install, FAQ: admin clicks, WebView2), screenshots
- `ARCHITECTURE.md` final, docs complete
- full manual checklist
- portable release build (`cargo tauri build`), smoke test on a clean Windows profile

Acceptance: performance bar measured and pasted raw; manual checklist fully green; the portable exe runs without an installer.

---

## 11. Performance and acceptance criteria (v1)

Measured with the engine’s own recorded timestamps, raw numbers pasted in chat:

| Metric | Target |
|---|---|
| 100 CPS, 60 s | mean within ±1% of 10 ms; no cumulative drift |
| 1000 CPS | best effort / stretch, documented actual |
| 1-hour interval | ±10 ms |
| CPU idle | < 1% |
| CPU at 100 CPS | < 3% |
| Stop latency | < 5 ms |

---

## 12. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Windows timer resolution limits high CPS | High-resolution waitable timer, `timeBeginPeriod(1)` fallback; measured in M2 |
| SendInput blocked by game anti-cheat | Documented limitation; out of scope |
| Clicks into elevated windows | Admin relaunch + UI hint |
| Stuck mouse button on panic | Invariant: always release on exit; dedicated tests |
| WebView2 missing on an old machine | README note; no bootstrapper in v1 |
| Tauri 3 is alpha | Pin Tauri 2 stable |
| `unsafe` WinAPI bugs | Isolated adapter, `// SAFETY:` comments, manual checklist |
| Sequence editor state gets messy in vanilla TS | Single small reducer store; if it hurts, record a deviation and reconsider |

---

## 13. v2 backlog

- drag points on an overlay
- session history persisted to disk
- installer + auto-update
- macro recording
- cross-platform adapters
- in-game overlay
- per-profile hotkeys, keyboard macro steps, per-step jitter override

---

## 14. Working agreements

- Architecture before implementation; changes are recorded in `ARCHITECTURE.md` (including its “Deliberate Deviations” section) before code.
- Raw test output in chat is the only accepted verification.
- No stubs, no silent `except`-equivalents, no hidden panics.
- Docs English; UI strings via i18n; chat Russian.
- The exact visual design is settled by a mock, not by more debate.
