// 3-second countdown capture of the cursor position.

import { invoke } from "@tauri-apps/api/core";

import type { CursorPosition } from "./api";
import { t } from "./i18n";

/** Run a 3 s countdown on `trigger`, then hand the cursor position to `onDone`. */
export function captureCursorPosition(
  trigger: HTMLButtonElement,
  onDone: (position: CursorPosition) => void,
  onError: (message: string) => void,
): void {
  let remaining = 3;
  trigger.disabled = true;
  trigger.textContent = t("field.pickCountdown", { n: remaining });
  const timer = window.setInterval(() => {
    remaining -= 1;
    if (remaining > 0) {
      trigger.textContent = t("field.pickCountdown", { n: remaining });
      return;
    }
    window.clearInterval(timer);
    trigger.disabled = false;
    trigger.textContent = t("field.pick");
    void invoke<CursorPosition>("capture_cursor_position")
      .then(onDone)
      .catch((error: unknown) => onError(String(error)));
  }, 1000);
}
