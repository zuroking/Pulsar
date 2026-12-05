# DESIGN.md

Pulsar's design system. The executable tokens live in
`crates/pulsar-app/ui/src/styles/tokens.css`; this document explains the rules.

## Principles

- **The tool disappears while it works.** The running state is one glance:
  status, count, CPS.
- **Red is an alarm, not decoration.** Red marks stop/danger and the brand
  pulse; it never marks a normal action.
- **Numbers are monospaced.** Interval, CPS and coordinates use JetBrains
  Mono so digits do not jitter.
- **Compact, not cramped.** Utility density with a 4 px spacing scale.

## Color

- Dark theme is the default; light theme is a user option.
- The red accent has 10 shades (`--red-50` … `--red-900`). It is used for:
  the Stop button, running indicators, the CPS graph line, active toggles and
  the header pulse dot.
- The Start button is a neutral light filled button with dark text.
- Exact shades are finalized with the M5 design mock.

## Typography

| Role | Font |
|---|---|
| UI | Inter Variable |
| Numbers (interval, CPS, coordinates) | JetBrains Mono |

Both fonts are bundled with the app so the interface looks identical on
every machine. Until the font files are added (M5), the UI falls back to the
system fonts declared after them in the tokens.

## Spacing, shape, motion

- Spacing: 4 px scale (`--space-1` … `--space-10`).
- Radii: `--radius-sm` 6, `--radius-md` 10, `--radius-lg` 14.
- Motion: 120–200 ms, `--ease-out`; no animation that hides state changes.

## Components

To be specified as they are built: button, input, segmented control, toggle,
step list, graph, toast, HUD. Each component spec lists states (default,
hover, active, focus-visible, disabled, running) before implementation.

## Windows

- Main window: configuration and statistics.
- HUD: compact always-on-top window, draggable, visible only while running,
  not click-through (it has a Stop button).

## Accessibility

- Focus-visible states for every interactive element.
- Keyboard navigation through the whole form.
- Contrast: text tokens are chosen against their surfaces, not eyeballed.
