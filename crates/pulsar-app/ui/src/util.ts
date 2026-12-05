// Small shared helpers for the UI.

/** Largest allowed delay or hold, in milliseconds (24 hours). */
export const MAX_DELAY_MS = 86_400_000;

/** Non-null element lookup: missing markup is a programming error. */
export function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`missing element #${id}`);
  }
  return element as T;
}

/** Parse and clamp a numeric input value. */
export function clampNumber(
  raw: string,
  min: number,
  max: number,
  fallback: number,
): number {
  const value = Number.parseInt(raw, 10);
  if (Number.isNaN(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}
