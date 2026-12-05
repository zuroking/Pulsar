# Pulsar

A fast, safe, good-looking auto clicker for Windows, written in Rust.

Pulsar is an open-source alternative to closed tools like OP Auto Clicker: the
usual click automation (interval, limit, mouse button, click type, global
hotkey) plus profiles, multi-point sequences, a scheduler, jitter, a compact
HUD and live CPS statistics.

**Status:** early development (`0.1.0`). Not released yet.

## Stack

- Rust (edition 2024) + Tauri 2
- `pulsar-core` — pure domain logic (no OS, no GUI)
- `pulsar-app` — Tauri shell, Windows adapters, web UI (vanilla TS + Vite)

## Build

Requirements: Windows 10/11, Rust 1.100+, Node 22+, WebView2 runtime
(ships with Windows 10/11).

```powershell
# frontend deps
npm --prefix crates/pulsar-app/ui install

# dev (window + hot reload)
cargo tauri dev

# checks
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Documentation

- [`PLAN.md`](PLAN.md) — agreed scope, architecture and milestones
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — locked architecture decisions
- [`DESIGN.md`](DESIGN.md) — design system
- [`AGENTS.md`](AGENTS.md) — how coding agents work in this repository

## License

MIT. See [`LICENSE`](LICENSE).
