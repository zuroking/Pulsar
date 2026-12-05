// Sequence editor: a reorderable list of click steps.

import type { ClickAction, MouseButton, Profile, RepeatMode, Step } from "../api";
import { captureCursorPosition } from "../capture";
import { t } from "../i18n";
import { MAX_DELAY_MS, byId, clampNumber } from "../util";

export interface SequenceMeta {
  repeat: RepeatMode;
  jitterPercent: number;
  clickLimit: number | null;
}

export interface SequenceEditor {
  /** Replace the editor contents with `profile`. */
  load(profile: Profile): void;
  /** Clear the editor back to one default step. */
  reset(): void;
  /** Current steps. */
  steps(): Step[];
  /** Current repeat/jitter/limit controls. */
  meta(): SequenceMeta;
  /** Re-render (for example after a language change). */
  refresh(): void;
}

function defaultStep(): Step {
  return {
    position: { mode: "cursor" },
    button: "left",
    action: { type: "click" },
    delay_before_ms: 100,
    delay_after_ms: 0,
  };
}

function cloneStep(step: Step): Step {
  return JSON.parse(JSON.stringify(step)) as Step;
}

export function mountSequenceEditor(
  onError: (message: string) => void,
): SequenceEditor {
  const list = byId<HTMLDivElement>("seq-steps");
  const addButton = byId<HTMLButtonElement>("seq-add");
  const repeatSelect = byId<HTMLSelectElement>("seq-repeat");
  const repeatValue = byId<HTMLInputElement>("seq-repeat-value");
  const repeatUnit = byId<HTMLSpanElement>("seq-repeat-unit");
  const jitterInput = byId<HTMLInputElement>("seq-jitter");
  const limitEnabled = byId<HTMLInputElement>("seq-limit-enabled");
  const limitInput = byId<HTMLInputElement>("seq-limit");

  let steps: Step[] = [defaultStep()];
  // Coordinates typed into the fixed-position inputs survive a switch to
  // Cursor mode and back; Position::Cursor has nowhere to store them.
  let draftCoordinates = new Map<Step, { x: number; y: number }>();
  let generation = 0;

  function card(step: Step, index: number): string {
    const position = step.position;
    const fixed = position.mode === "fixed";
    const x = position.mode === "fixed" ? position.x : 0;
    const y = position.mode === "fixed" ? position.y : 0;
    const action = step.action.type;
    const hold = step.action.type === "hold" ? step.action.duration_ms : 100;
    const buttons = (["left", "middle", "right"] as const)
      .map(
        (value) =>
          `<button type="button" class="segmented__item ${step.button === value ? "is-active" : ""}" data-value="${value}">${t(`field.${value}`)}</button>`,
      )
      .join("");
    return `
      <article class="step-card" data-index="${index}">
        <header class="step-card__header">
          <span class="step-card__index">${index + 1}</span>
          <div class="step-card__actions">
            <button type="button" class="icon-button" data-act="up" title="${t("seq.moveUp")}" ${index === 0 ? "disabled" : ""}>↑</button>
            <button type="button" class="icon-button" data-act="down" title="${t("seq.moveDown")}">↓</button>
            <button type="button" class="icon-button" data-act="duplicate" title="${t("seq.duplicate")}">⧉</button>
            <button type="button" class="icon-button" data-act="delete" title="${t("seq.delete")}" ${steps.length === 1 ? "disabled" : ""}>✕</button>
          </div>
        </header>
        <div class="field__row">
          <label class="radio"><input type="radio" name="seq-pos-${index}" value="cursor" ${fixed ? "" : "checked"} /> ${t("field.cursor")}</label>
          <label class="radio"><input type="radio" name="seq-pos-${index}" value="fixed" ${fixed ? "checked" : ""} /> ${t("field.fixed")}</label>
          <input class="input input--num" data-field="x" type="number" value="${x}" aria-label="${t("field.xAria")}" ${fixed ? "" : "hidden"} />
          <input class="input input--num" data-field="y" type="number" value="${y}" aria-label="${t("field.yAria")}" ${fixed ? "" : "hidden"} />
          <button type="button" class="button button--ghost" data-act="pick">${t("field.pick")}</button>
        </div>
        <div class="field__row">
          <div class="segmented" data-field="button">${buttons}</div>
          <select class="input" data-field="action" aria-label="${t("field.action")}">
            <option value="click" ${action === "click" ? "selected" : ""}>${t("field.click")}</option>
            <option value="double" ${action === "double-click" ? "selected" : ""}>${t("field.double")}</option>
            <option value="hold" ${action === "hold" ? "selected" : ""}>${t("field.hold")}</option>
          </select>
          <input class="input input--num" data-field="hold" type="number" min="1" max="${MAX_DELAY_MS}" value="${hold}" aria-label="${t("field.holdDuration")}" ${action === "hold" ? "" : "hidden"} />
          <span class="unit">${t("seq.before")}</span>
          <input class="input input--num" data-field="before" type="number" min="0" max="${MAX_DELAY_MS}" value="${step.delay_before_ms}" aria-label="${t("seq.before")}" />
          <span class="unit">${t("seq.after")}</span>
          <input class="input input--num" data-field="after" type="number" min="0" max="${MAX_DELAY_MS}" value="${step.delay_after_ms}" aria-label="${t("seq.after")}" />
        </div>
      </article>`;
  }

  function render(): void {
    generation += 1;
    list.innerHTML = steps.map((step, index) => card(step, index)).join("");
  }

  function syncRepeatVisibility(): void {
    const mode = repeatSelect.value;
    repeatValue.hidden = mode === "forever";
    repeatUnit.hidden = mode === "forever";
    repeatUnit.textContent = mode === "duration" ? t("seq.seconds") : "×";
  }

  function locate(target: HTMLElement): { step: Step; index: number; card: HTMLElement } | null {
    const element = target.closest<HTMLElement>(".step-card");
    if (!element) {
      return null;
    }
    const index = Number(element.dataset.index);
    const step = steps[index];
    return step ? { step, index, card: element } : null;
  }

  function actionFrom(value: string, step: Step): ClickAction {
    if (value === "hold") {
      return {
        type: "hold",
        duration_ms: step.action.type === "hold" ? step.action.duration_ms : 100,
      };
    }
    return value === "double" ? { type: "double-click" } : { type: "click" };
  }

  list.addEventListener("input", (event) => {
    const target = event.target;
    if (!(target instanceof HTMLInputElement)) {
      return;
    }
    const found = locate(target);
    if (!found) {
      return;
    }
    switch (target.dataset.field) {
      case "x": {
        if (found.step.position.mode === "fixed") {
          const value = clampNumber(target.value, -32_768, 32_767, 0);
          found.step.position.x = value;
          target.value = String(value);
          rememberCoordinates(found.step);
        }
        break;
      }
      case "y": {
        if (found.step.position.mode === "fixed") {
          const value = clampNumber(target.value, -32_768, 32_767, 0);
          found.step.position.y = value;
          target.value = String(value);
          rememberCoordinates(found.step);
        }
        break;
      }
      case "hold": {
        if (found.step.action.type === "hold") {
          const value = clampNumber(target.value, 1, MAX_DELAY_MS, 100);
          found.step.action.duration_ms = value;
          target.value = String(value);
        }
        break;
      }
      case "before": {
        const value = clampNumber(target.value, 0, MAX_DELAY_MS, 0);
        found.step.delay_before_ms = value;
        target.value = String(value);
        break;
      }
      case "after": {
        const value = clampNumber(target.value, 0, MAX_DELAY_MS, 0);
        found.step.delay_after_ms = value;
        target.value = String(value);
        break;
      }
      default:
        break;
    }
  });

  function rememberCoordinates(step: Step): void {
    if (step.position.mode === "fixed") {
      draftCoordinates.set(step, { x: step.position.x, y: step.position.y });
    }
  }

  function restoreCoordinates(step: Step): { x: number; y: number } {
    return draftCoordinates.get(step) ?? { x: 0, y: 0 };
  }

  list.addEventListener("change", (event) => {
    const target = event.target;
    if (!(target instanceof HTMLInputElement || target instanceof HTMLSelectElement)) {
      return;
    }
    const found = locate(target);
    if (!found) {
      return;
    }
    if (target instanceof HTMLInputElement && target.type === "radio") {
      if (target.value === "fixed") {
        const draft = restoreCoordinates(found.step);
        found.step.position = { mode: "fixed", x: draft.x, y: draft.y };
      } else {
        rememberCoordinates(found.step);
        found.step.position = { mode: "cursor" };
      }
      render();
      return;
    }
    if (target instanceof HTMLSelectElement && target.dataset.field === "action") {
      found.step.action = actionFrom(target.value, found.step);
      render();
    }
  });

  list.addEventListener("click", (event) => {
    const target = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-act], .segmented__item",
    );
    if (!target) {
      return;
    }
    const found = locate(target);
    if (!found) {
      return;
    }
    if (target.classList.contains("segmented__item")) {
      found.step.button = (target.dataset.value ?? "left") as MouseButton;
      for (const item of found.card.querySelectorAll<HTMLElement>(
        '[data-field="button"] .segmented__item',
      )) {
        item.classList.toggle("is-active", item === target);
      }
      return;
    }
    switch (target.dataset.act) {
      case "up": {
        const previous = steps[found.index - 1];
        if (previous) {
          steps[found.index - 1] = found.step;
          steps[found.index] = previous;
          render();
        }
        break;
      }
      case "down": {
        const next = steps[found.index + 1];
        if (next) {
          steps[found.index + 1] = found.step;
          steps[found.index] = next;
          render();
        }
        break;
      }
      case "duplicate":
        steps.splice(found.index + 1, 0, cloneStep(found.step));
        render();
        break;
      case "delete":
        if (steps.length > 1) {
          steps.splice(found.index, 1);
          render();
        }
        break;
      case "pick": {
        const fromGeneration = generation;
        captureCursorPosition(
          target as HTMLButtonElement,
          (position) => {
            // The card may have been re-rendered or deleted during the
            // 3-second countdown; only apply to the same step instance.
            if (fromGeneration !== generation || steps[found.index] !== found.step) {
              return;
            }
            found.step.position = { mode: "fixed", x: position.x, y: position.y };
            rememberCoordinates(found.step);
            render();
          },
          onError,
        );
        break;
      }
      default:
        break;
    }
  });

  addButton.addEventListener("click", () => {
    steps.push(defaultStep());
    render();
  });

  repeatSelect.addEventListener("change", syncRepeatVisibility);
  limitEnabled.addEventListener("change", () => {
    limitInput.disabled = !limitEnabled.checked;
  });

  syncRepeatVisibility();

  return {
    load(profile: Profile): void {
      draftCoordinates.clear();
      steps =
        profile.steps.length > 0
          ? profile.steps.map(cloneStep)
          : [defaultStep()];
      for (const step of steps) {
        if (step.position.mode === "fixed") {
          rememberCoordinates(step);
        }
      }
      repeatSelect.value = profile.repeat.mode;
      if (profile.repeat.mode === "cycles") {
        repeatValue.value = String(profile.repeat.count);
      } else if (profile.repeat.mode === "duration") {
        repeatValue.value = String(Math.max(1, Math.round(profile.repeat.ms / 1000)));
      }
      syncRepeatVisibility();
      jitterInput.value = String(profile.jitter_percent);
      limitEnabled.checked = profile.click_limit !== null;
      limitInput.disabled = !limitEnabled.checked;
      limitInput.value = String(profile.click_limit ?? 100);
      render();
    },
    reset(): void {
      draftCoordinates.clear();
      steps = [defaultStep()];
      repeatSelect.value = "forever";
      syncRepeatVisibility();
      jitterInput.value = "0";
      limitEnabled.checked = false;
      limitInput.disabled = true;
      limitInput.value = "100";
      render();
    },
    steps(): Step[] {
      return steps.map(cloneStep);
    },
    meta(): SequenceMeta {
      const mode = repeatSelect.value;
      let repeat: RepeatMode = { mode: "forever" };
      if (mode === "cycles") {
        repeat = { mode: "cycles", count: clampNumber(repeatValue.value, 1, 1_000_000, 10) };
      } else if (mode === "duration") {
        repeat = {
          mode: "duration",
          ms: clampNumber(repeatValue.value, 1, 86_400, 10) * 1000,
        };
      }
      return {
        repeat,
        jitterPercent: clampNumber(jitterInput.value, 0, 100, 0),
        clickLimit: limitEnabled.checked
          ? clampNumber(limitInput.value, 1, Number.MAX_SAFE_INTEGER, 100)
          : null,
      };
    },
    refresh(): void {
      render();
      syncRepeatVisibility();
    },
  };
}
