// Shared display formatting for the main window and the HUD.

/** One-line progress text. */
export function formatProgress(clicks: number, cps: number): string {
  return `${clicks} clicks · ${cps.toFixed(1)} CPS`;
}
