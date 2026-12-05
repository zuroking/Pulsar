// Shared display formatting for the main window and the HUD.
// Language-neutral on purpose: the HUD does not load the i18n dictionaries.

/** One-line progress text. */
export function formatProgress(clicks: number, cps: number): string {
  return `${clicks} · ${cps.toFixed(1)} CPS`;
}
