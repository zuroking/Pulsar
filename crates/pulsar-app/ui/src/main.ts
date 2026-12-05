import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  CursorPosition,
  MouseButton,
  Profile,
  ProgressReport,
  RunReport,
  Status,
} from "./api";
import { formatProgress } from "./format";

const MAX_DELAY_MS = 86_400_000;

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`missing element #${id}`);
  }
  return element as T;
}

const intervalInput = byId<HTMLInputElement>("interval");
const cpsOutput = byId<HTMLOutputElement>("cps");
const buttonGroup = byId<HTMLDivElement>("button");
const actionSelect = byId<HTMLSelectElement>("action");
const holdInput = byId<HTMLInputElement>("hold-ms");
const holdUnit = byId<HTMLSpanElement>("hold-unit");
const fixedCoords = byId<HTMLDivElement>("fixed-coords");
const posX = byId<HTMLInputElement>("pos-x");
const posY = byId<HTMLInputElement>("pos-y");
const captureButton = byId<HTMLButtonElement>("capture");
const limitEnabled = byId<HTMLInputElement>("limit-enabled");
const limitInput = byId<HTMLInputElement>("limit");
const startButton = byId<HTMLButtonElement>("start");
const stopButton = byId<HTMLButtonElement>("stop");
const statusText = byId<HTMLSpanElement>("status");
const progressText = byId<HTMLSpanElement>("progress");

// ---------- live state: one small reducer ----------

interface LiveState {
  running: boolean;
  status: string;
  progress: string;
}

let live: LiveState = { running: false, status: "Idle", progress: "" };

function render(): void {
  startButton.disabled = live.running;
  stopButton.disabled = !live.running;
  statusText.textContent = live.status;
  statusText.classList.toggle("is-running", live.running);
  progressText.textContent = live.progress;
}

function dispatch(patch: Partial<LiveState>): void {
  live = { ...live, ...patch };
  render();
}

// Counts engine events so a stale `get_status` snapshot cannot overwrite
// newer live state.
let engineEvents = 0;

function noteEngineEvent(): void {
  engineEvents += 1;
}

// ---------- form ----------

let selectedButton: MouseButton = "left";

function newId(): string {
  if (typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = ((bytes[6] ?? 0) & 0x0f) | 0x40;
  bytes[8] = ((bytes[8] ?? 0) & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function clampNumber(raw: string, min: number, max: number, fallback: number): number {
  const value = Number.parseInt(raw, 10);
  if (Number.isNaN(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

function selectedPositionMode(): "cursor" | "fixed" {
  const checked = document.querySelector<HTMLInputElement>('input[name="position"]:checked');
  return checked?.value === "fixed" ? "fixed" : "cursor";
}

function updateCps(): void {
  const interval = clampNumber(intervalInput.value, 1, MAX_DELAY_MS, 100);
  const hold =
    actionSelect.value === "hold" ? clampNumber(holdInput.value, 1, MAX_DELAY_MS, 100) : 0;
  cpsOutput.textContent = `≈ ${(1000 / (interval + hold)).toFixed(1)} CPS`;
}

function buildProfile(): Profile {
  const interval = clampNumber(intervalInput.value, 1, MAX_DELAY_MS, 100);
  const action = actionSelect.value;
  const position =
    selectedPositionMode() === "fixed"
      ? {
          mode: "fixed" as const,
          x: clampNumber(posX.value, -32_768, 32_767, 0),
          y: clampNumber(posY.value, -32_768, 32_767, 0),
        }
      : { mode: "cursor" as const };
  const clickAction =
    action === "hold"
      ? { type: "hold" as const, duration_ms: clampNumber(holdInput.value, 1, MAX_DELAY_MS, 100) }
      : action === "double"
        ? { type: "double-click" as const }
        : { type: "click" as const };

  return {
    id: newId(),
    name: "Quick run",
    steps: [
      {
        position,
        button: selectedButton,
        action: clickAction,
        delay_before_ms: interval,
        delay_after_ms: 0,
      },
    ],
    repeat: { mode: "forever" },
    jitter_percent: 0,
    click_limit: limitEnabled.checked
      ? clampNumber(limitInput.value, 1, Number.MAX_SAFE_INTEGER, 100)
      : null,
  };
}

async function start(): Promise<void> {
  try {
    await invoke("start_run", { profile: buildProfile() });
  } catch (error) {
    dispatch({ status: `Error: ${String(error)}` });
  }
}

async function stop(): Promise<void> {
  try {
    await invoke("stop_run");
  } catch (error) {
    dispatch({ status: `Error: ${String(error)}` });
  }
}

// ---------- wiring ----------

intervalInput.addEventListener("input", updateCps);

buttonGroup.addEventListener("click", (event) => {
  const target = (event.target as HTMLElement).closest<HTMLButtonElement>(".segmented__item");
  if (!target) {
    return;
  }
  selectedButton = (target.dataset.value ?? "left") as MouseButton;
  for (const item of buttonGroup.querySelectorAll<HTMLButtonElement>(".segmented__item")) {
    const active = item === target;
    item.classList.toggle("is-active", active);
    item.setAttribute("aria-checked", String(active));
  }
});

actionSelect.addEventListener("change", () => {
  const hold = actionSelect.value === "hold";
  holdInput.hidden = !hold;
  holdUnit.hidden = !hold;
  updateCps();
});

holdInput.addEventListener("input", updateCps);

for (const radio of document.querySelectorAll<HTMLInputElement>('input[name="position"]')) {
  radio.addEventListener("change", () => {
    fixedCoords.hidden = selectedPositionMode() !== "fixed";
  });
}

captureButton.addEventListener("click", () => {
  let remaining = 3;
  captureButton.disabled = true;
  captureButton.textContent = `Pick ${remaining}…`;
  const timer = window.setInterval(() => {
    remaining -= 1;
    if (remaining > 0) {
      captureButton.textContent = `Pick ${remaining}…`;
      return;
    }
    window.clearInterval(timer);
    captureButton.disabled = false;
    captureButton.textContent = "Pick…";
    void invoke<CursorPosition>("capture_cursor_position")
      .then((position) => {
        posX.value = String(position.x);
        posY.value = String(position.y);
        const fixedRadio = document.querySelector<HTMLInputElement>(
          'input[name="position"][value="fixed"]',
        );
        if (fixedRadio) {
          fixedRadio.checked = true;
          fixedRadio.dispatchEvent(new Event("change"));
        }
      })
      .catch((error: unknown) => dispatch({ status: `Error: ${String(error)}` }));
  }, 1000);
});

limitEnabled.addEventListener("change", () => {
  limitInput.disabled = !limitEnabled.checked;
});

startButton.addEventListener("click", () => void start());
stopButton.addEventListener("click", () => void stop());

void listen("engine://started", () => {
  noteEngineEvent();
  dispatch({ running: true, status: "Running", progress: "" });
});

void listen<ProgressReport>("engine://progress", ({ payload }) => {
  noteEngineEvent();
  dispatch({
    running: true,
    status: "Running",
    progress: formatProgress(payload.clicks, payload.cps),
  });
});

void listen<RunReport>("engine://stopped", ({ payload }) => {
  noteEngineEvent();
  const reason = payload.error
    ? `${payload.stop_reason}: ${payload.error}`
    : payload.stop_reason;
  dispatch({
    running: false,
    status: "Idle",
    progress: `${payload.clicks} clicks · ${reason}`,
  });
});

const snapshotAt = engineEvents;
void invoke<Status>("get_status")
  .then((status) => {
    if (engineEvents === snapshotAt && !live.running) {
      dispatch({
        running: status.running,
        status: status.running ? "Running" : "Idle",
      });
    }
  })
  .catch((error: unknown) => dispatch({ status: `Error: ${String(error)}` }));

render();
updateCps();
