# AGENTS.md

Pulsar is a Windows auto clicker: Rust + Tauri 2 desktop app. This file is the
single source of truth for how agents work in this repository. Other
agent-instruction files (`CLAUDE.md`, `GEMINI.md`, `.cursor/rules`,
`.github/copilot-instructions.md`, `.windsurfrules`, `.clinerules`) only point
here; never duplicate rules into them.

## Project layout

```
Pulsar/
├─ crates/pulsar-core/   # pure domain: model, scheduler, engine, ports, stats
├─ crates/pulsar-app/    # Tauri shell, Windows adapters, web UI
│  └─ ui/                # vanilla TS + Vite frontend
├─ PLAN.md               # agreed scope, architecture and milestones
├─ ARCHITECTURE.md       # locked decisions + Deliberate Deviations
├─ DESIGN.md             # design system
└─ .github/workflows/    # CI
```

## Commands

Run from the repository root.

| Task | Command |
|---|---|
| Format check | `cargo fmt --check` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Tests | `cargo test --workspace` |
| Frontend deps | `npm --prefix crates/pulsar-app/ui install` |
| Frontend build | `npm --prefix crates/pulsar-app/ui run build` |
| Dev app | run `tauri dev` from `crates/pulsar-app` (CLI is `@tauri-apps/cli` in `ui/`) |
| Release build | run `tauri build --no-bundle` from `crates/pulsar-app` |

## Language

- Chat with the owner: Russian, direct and concise.
- Code, identifiers, comments, commit messages, documentation: English.
- UI strings: through the i18n layer (`ui/src/i18n`), RU/EN.

## Architecture rules

- Dependency direction: `pulsar-app` → `pulsar-core`. `pulsar-core` never
  depends on Tauri, `windows` or any GUI/OS crate.
- `pulsar-core` holds the domain: click plan model, scheduler, engine,
  ports (`Clock`, `InputBackend`) and statistics.
- Windows-specific code lives only in
  `crates/pulsar-app/src/platform/windows.rs` (and FFI declarations).
- `unsafe` is allowed only in the platform adapter, and every block needs a
  `// SAFETY:` comment explaining the invariant.
- The engine is a unified sequence engine: a profile is a list of steps; the
  simple mode is a one-step sequence. Do not add a second engine.
- Timing uses absolute deadlines with drift correction, never accumulated
  sleeps.
- Any change to the architecture is recorded in `ARCHITECTURE.md` first,
  including its “Deliberate Deviations” section.

## Code rules

- Edition 2024, `rust-version = 1.100`.
- No stubs: no `todo!()`, `unimplemented!()`, placeholder functions or dead
  modules.
- No `unwrap`/`expect` in production paths; tests may use them. Errors use
  `thiserror` and are surfaced to the UI.
- `clippy -D warnings` is a gate, not a suggestion.
- Frontend: vanilla TypeScript, strict mode, no framework; state lives in one
  small reducer store; styling through the CSS tokens in
  `ui/src/styles/tokens.css`.
- Prefer the smallest dependency that solves the problem; justify every new
  crate in the commit message.

## Testing rules

- Core logic is tested with a virtual clock and a fake `InputBackend`;
  never `sleep` in unit tests.
- Real input is verified with the manual checklist in `PLAN.md` §8.3.
- Raw `cargo test` output must be pasted into chat before a milestone is
  accepted. Summaries are not evidence.
- Bug fixes start with a failing test that reproduces the bug.

## Documentation rules

- `PLAN.md` is the agreed scope; `ARCHITECTURE.md` is the locked design;
  `DESIGN.md` is the design system.
- Update the relevant document in the same change that updates the code.
- Keep documents bilingual only where the owner asks; default is English.

## Workflow protocol

1. Architecture before implementation: read `ARCHITECTURE.md` (and
   `PLAN.md`) before writing code.
2. Grill-me is a one-time adversarial pass on the architecture draft, not
   per module.
3. Implement in small, verifiable increments (milestones M0–M5 in
   `PLAN.md`).
4. Run `cargo fmt`, `cargo clippy`, `cargo test` (and the frontend build)
   and paste the raw output in chat.
5. Code review the diff since the last fixed point before declaring a
   milestone done.
6. Update docs, then commit locally. Never push or publish without the
   owner's explicit permission.

## Git

- Local commits are allowed; `git push`, publishing and anything that leaves
  this machine require explicit permission.
- Commit messages: imperative, English, one logical change per commit.
