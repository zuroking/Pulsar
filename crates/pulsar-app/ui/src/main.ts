import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  AppSettings,
  CursorPosition,
  HotkeyBinding,
  MouseButton,
  Profile,
  ProgressReport,
  ProfilesFile,
  RunReport,
  Status,
  Step,
} from "./api";
import { formatProgress } from "./format";
import { applyTranslations, setLanguage, systemLanguage, t } from "./i18n";
import { dispatch, getState, subscribe } from "./store";

const MAX_DELAY_MS = 86_400_000;

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`missing element #${id}`);
  }
  return element as T;
}

function clampNumber(raw: string, min: number, max: number, fallback: number): number {
  const value = Number.parseInt(raw, 10);
  if (Number.isNaN(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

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

// ---------- elements ----------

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
const hotkeyHint = byId<HTMLParagraphElement>("hotkey-hint");

const profileSelect = byId<HTMLSelectElement>("profile-select");
const profileName = byId<HTMLInputElement>("profile-name");
const profileSave = byId<HTMLButtonElement>("profile-save");
const profileDelete = byId<HTMLButtonElement>("profile-delete");

const scheduleEnabled = byId<HTMLInputElement>("schedule-enabled");
const scheduleTime = byId<HTMLInputElement>("schedule-time");
const scheduleDurationEnabled = byId<HTMLInputElement>("schedule-duration-enabled");
const scheduleDuration = byId<HTMLInputElement>("schedule-duration");
const scheduleArm = byId<HTMLButtonElement>("schedule-arm");
const scheduleCancel = byId<HTMLButtonElement>("schedule-cancel");
const scheduleStatus = byId<HTMLSpanElement>("schedule-status");

const themeGroup = byId<HTMLDivElement>("theme");
const languageGroup = byId<HTMLDivElement>("language");
const hotkeyStartStop = byId<HTMLButtonElement>("hotkey-start-stop");
const hotkeyEmergency = byId<HTMLButtonElement>("hotkey-emergency");
const alwaysOnTop = byId<HTMLInputElement>("setting-always-on-top");
const autostart = byId<HTMLInputElement>("setting-autostart");
const relaunchAdmin = byId<HTMLButtonElement>("relaunch-admin");

let selectedButton: MouseButton = "left";
let capturing: "start_stop" | "emergency" | null = null;
/** The profile currently loaded into the form, if any. */
let loadedProfile: Profile | null = null;

// ---------- rendering ----------

subscribe(render);

function render(): void {
  const state = getState();
  startButton.disabled = state.running;
  stopButton.disabled = !state.running;
  statusText.textContent = state.statusDetail
    ? `${t(state.statusKey)}: ${state.statusDetail}`
    : t(state.statusKey);
  statusText.classList.toggle("is-running", state.running);
  progressText.textContent = state.progress;
  hotkeyHint.textContent = t("hotkey.hint", {
    startStop: state.settings?.hotkey_start_stop.label ?? "F6",
    emergencyStop: state.settings?.hotkey_emergency_stop.label ?? "Esc",
  });
  scheduleStatus.textContent = state.scheduleKey
    ? t(state.scheduleKey, { time: state.scheduleTime })
    : "";
  if (state.settings) {
    hotkeyStartStop.textContent = state.settings.hotkey_start_stop.label;
    hotkeyEmergency.textContent = state.settings.hotkey_emergency_stop.label;
  }
}

// ---------- tabs ----------

for (const button of document.querySelectorAll<HTMLButtonElement>(".tabs__item")) {
  button.addEventListener("click", () => {
    for (const item of document.querySelectorAll<HTMLButtonElement>(".tabs__item")) {
      const active = item === button;
      item.classList.toggle("is-active", active);
      item.setAttribute("aria-selected", String(active));
    }
    for (const tab of document.querySelectorAll<HTMLElement>(".tab")) {
      const active = tab.id === `tab-${button.dataset.tab}`;
      tab.classList.toggle("is-active", active);
      tab.hidden = !active;
    }
  });
}

// ---------- segmented groups ----------

function setSegmented(group: HTMLElement, value: string): void {
  for (const item of group.querySelectorAll<HTMLButtonElement>(".segmented__item")) {
    const active = item.dataset.value === value;
    item.classList.toggle("is-active", active);
    if (item.hasAttribute("role")) {
      item.setAttribute("aria-checked", String(active));
    }
  }
}

function bindSegmented(group: HTMLElement, onSelect: (value: string) => void): void {
  group.addEventListener("click", (event) => {
    const target = (event.target as HTMLElement).closest<HTMLButtonElement>(".segmented__item");
    if (!target) {
      return;
    }
    const value = target.dataset.value ?? "";
    setSegmented(group, value);
    onSelect(value);
  });
}

bindSegmented(buttonGroup, (value) => {
  selectedButton = value as MouseButton;
});

bindSegmented(themeGroup, (value) => {
  void updateSettings({ theme: value === "light" ? "light" : "dark" });
});

bindSegmented(languageGroup, (value) => {
  const language = value === "ru" ? "ru" : "en";
  setLanguage(language);
  void updateSettings({ language });
});
// ---------- simple form ----------

function selectedPositionMode(): "cursor" | "fixed" {
  const checked = document.querySelector<HTMLInputElement>('input[name="position"]:checked');
  return checked?.value === "fixed" ? "fixed" : "cursor";
}

function updateCps(): void {
  const interval = clampNumber(intervalInput.value, 1, MAX_DELAY_MS, 100);
  const hold =
    actionSelect.value === "hold"
      ? clampNumber(holdInput.value, 1, MAX_DELAY_MS, 100)
      : 0;
  cpsOutput.textContent = `≈ ${(1000 / (interval + hold)).toFixed(1)} CPS`;
}

function updateHoldVisibility(): void {
  const hold = actionSelect.value === "hold";
  holdInput.hidden = !hold;
  holdUnit.hidden = !hold;
}

function updateFixedVisibility(): void {
  fixedCoords.hidden = selectedPositionMode() !== "fixed";
}

function formStep(): Step {
  const interval = clampNumber(intervalInput.value, 1, MAX_DELAY_MS, 100);
  const position =
    selectedPositionMode() === "fixed"
      ? {
          mode: "fixed" as const,
          x: clampNumber(posX.value, -32_768, 32_767, 0),
          y: clampNumber(posY.value, -32_768, 32_767, 0),
        }
      : { mode: "cursor" as const };
  const action =
    actionSelect.value === "hold"
      ? {
          type: "hold" as const,
          duration_ms: clampNumber(holdInput.value, 1, MAX_DELAY_MS, 100),
        }
      : actionSelect.value === "double"
        ? { type: "double-click" as const }
        : { type: "click" as const };
  return {
    position,
    button: selectedButton,
    action,
    delay_before_ms: interval,
    delay_after_ms: 0,
  };
}

function buildProfile(id: string | null): Profile {
  // The simple form cannot edit these, so keep what the loaded profile had.
  const preserved = loadedProfile && loadedProfile.id === id ? loadedProfile : null;
  return {
    id: id ?? newId(),
    name: profileName.value.trim() || "Default",
    steps: [formStep()],
    repeat: preserved?.repeat ?? { mode: "forever" },
    jitter_percent: preserved?.jitter_percent ?? 0,
    click_limit: limitEnabled.checked
      ? clampNumber(limitInput.value, 1, Number.MAX_SAFE_INTEGER, 100)
      : null,
  };
}

function loadProfileIntoForm(profile: Profile): void {
  loadedProfile = profile;
  const step = profile.steps[0];
  if (!step) {
    return;
  }
  intervalInput.value = String(step.delay_before_ms);
  selectedButton = step.button;
  setSegmented(buttonGroup, step.button);
  if (step.action.type === "hold") {
    actionSelect.value = "hold";
    holdInput.value = String(step.action.duration_ms);
  } else if (step.action.type === "double-click") {
    actionSelect.value = "double";
  } else {
    actionSelect.value = "click";
  }
  const fixed =
    step.position.mode === "fixed"
      ? step.position
      : { mode: "fixed" as const, x: 0, y: 0 };
  const radio = document.querySelector<HTMLInputElement>(
    `input[name="position"][value="${step.position.mode === "fixed" ? "fixed" : "cursor"}"]`,
  );
  if (radio) {
    radio.checked = true;
  }
  posX.value = String(fixed.x);
  posY.value = String(fixed.y);
  limitEnabled.checked = profile.click_limit !== null;
  limitInput.disabled = !limitEnabled.checked;
  limitInput.value = String(profile.click_limit ?? 100);
  profileName.value = profile.name;
  updateHoldVisibility();
  updateFixedVisibility();
  updateCps();
}

intervalInput.addEventListener("input", updateCps);
holdInput.addEventListener("input", updateCps);

actionSelect.addEventListener("change", () => {
  updateHoldVisibility();
  updateCps();
});

for (const radio of document.querySelectorAll<HTMLInputElement>('input[name="position"]')) {
  radio.addEventListener("change", updateFixedVisibility);
}

captureButton.addEventListener("click", () => {
  let remaining = 3;
  captureButton.disabled = true;
  captureButton.textContent = t("field.pickCountdown", { n: remaining });
  const timer = window.setInterval(() => {
    remaining -= 1;
    if (remaining > 0) {
      captureButton.textContent = t("field.pickCountdown", { n: remaining });
      return;
    }
    window.clearInterval(timer);
    captureButton.disabled = false;
    captureButton.textContent = t("field.pick");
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
      .catch((error: unknown) => showError(String(error)));
  }, 1000);
});

limitEnabled.addEventListener("change", () => {
  limitInput.disabled = !limitEnabled.checked;
});

// ---------- profiles ----------

function renderProfileSelect(): void {
  const state = getState();
  profileSelect.textContent = "";
  const fresh = document.createElement("option");
  fresh.value = "";
  fresh.textContent = t("profile.new");
  profileSelect.append(fresh);
  for (const profile of state.profiles.profiles) {
    const option = document.createElement("option");
    option.value = profile.id;
    option.textContent = profile.name;
    profileSelect.append(option);
  }
  profileSelect.value = state.selectedId ?? "";
  profileDelete.disabled = state.selectedId === null;
  profileSave.disabled =
    state.selectedId !== null &&
    (state.profiles.profiles.find((saved) => saved.id === state.selectedId)?.steps
      .length ?? 0) > 1;
}

profileSelect.addEventListener("change", () => {
  const id = profileSelect.value || null;
  dispatch({ selectedId: id });
  const profile = getState().profiles.profiles.find((saved) => saved.id === id);
  if (profile) {
    loadProfileIntoForm(profile);
    void invoke("select_profile", { id }).catch((error: unknown) =>
      showError(String(error)),
    );
  } else {
    profileName.value = "";
  }
  renderProfileSelect();
});

profileSave.addEventListener("click", () => {
  void (async () => {
    try {
      const file = await invoke<ProfilesFile>("save_profile", {
        profile: buildProfile(getState().selectedId),
      });
      dispatch({ profiles: file, selectedId: file.selected });
      renderProfileSelect();
    } catch (error) {
      showError(String(error));
    }
  })();
});

profileDelete.addEventListener("click", () => {
  const id = getState().selectedId;
  if (!id) {
    return;
  }
  void (async () => {
    try {
      const file = await invoke<ProfilesFile>("delete_profile", { id });
      dispatch({ profiles: file, selectedId: file.selected });
      renderProfileSelect();
      if (file.selected) {
        const profile = file.profiles.find((saved) => saved.id === file.selected);
        if (profile) {
          loadProfileIntoForm(profile);
        }
      }
    } catch (error) {
      showError(String(error));
    }
  })();
});

// ---------- settings ----------

function applyTheme(theme: "dark" | "light"): void {
  document.documentElement.dataset.theme = theme;
}

async function updateSettings(patch: Partial<AppSettings>): Promise<void> {
  // Serialize saves so two quick changes cannot overwrite each other.
  const task = async (): Promise<void> => {
    const current = getState().settings;
    if (!current) {
      return;
    }
    const next: AppSettings = { ...current, ...patch };
    try {
      await invoke("save_settings", { settings: next });
    } catch (error) {
      showError(String(error));
      return;
    }
    dispatch({ settings: next });
    applyTheme(next.theme);
    setSegmented(themeGroup, next.theme);
    setSegmented(languageGroup, next.language ?? systemLanguage());
  };
  const result = saveQueue.then(task);
  saveQueue = result;
  return result;
}

let saveQueue: Promise<void> = Promise.resolve();

alwaysOnTop.addEventListener("change", () => {
  void updateSettings({ always_on_top: alwaysOnTop.checked });
});

autostart.addEventListener("change", () => {
  void (async () => {
    try {
      const enabled = await invoke<boolean>("set_autostart", {
        enabled: autostart.checked,
      });
      autostart.checked = enabled;
    } catch (error) {
      showError(String(error));
      autostart.checked = !autostart.checked;
    }
  })();
});

relaunchAdmin.addEventListener("click", () => {
  void invoke("relaunch_as_admin").catch((error: unknown) => showError(String(error)));
});

// Hotkey capture: KeyboardEvent.keyCode is the Windows virtual-key code.
document.addEventListener("keydown", (event) => {
  if (!capturing) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  const which = capturing;
  capturing = null;
  const binding: HotkeyBinding = {
    vk: event.keyCode,
    ctrl: event.ctrlKey,
    alt: event.altKey,
    shift: event.shiftKey,
    win: event.metaKey,
    label: hotkeyLabel(event),
  };
  void applyHotkey(which, binding);
});

function hotkeyLabel(event: KeyboardEvent): string {
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Win");
  parts.push(displayKey(event.key));
  return parts.join("+");
}

function displayKey(key: string): string {
  if (key === " ") return "Space";
  if (key === "Escape") return "Esc";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

async function applyHotkey(
  which: "start_stop" | "emergency",
  binding: HotkeyBinding,
): Promise<void> {
  try {
    await invoke("test_hotkey", { binding, isStartStop: which === "start_stop" });
  } catch {
    showError(t("hotkey.conflict"));
    render();
    return;
  }
  if (which === "start_stop") {
    await updateSettings({ hotkey_start_stop: binding });
  } else {
    await updateSettings({ hotkey_emergency_stop: binding });
  }
  render();
}

function startCapture(which: "start_stop" | "emergency"): void {
  capturing = which;
  const button = which === "start_stop" ? hotkeyStartStop : hotkeyEmergency;
  button.textContent = t("settings.pressKey");
}

hotkeyStartStop.addEventListener("click", () => startCapture("start_stop"));
hotkeyEmergency.addEventListener("click", () => startCapture("emergency"));

// ---------- schedule ----------

scheduleEnabled.addEventListener("change", () => {
  scheduleTime.disabled = !scheduleEnabled.checked;
});

scheduleDurationEnabled.addEventListener("change", () => {
  scheduleDuration.disabled = !scheduleDurationEnabled.checked;
});

scheduleArm.addEventListener("click", () => {
  void (async () => {
    const startAt = scheduleStartAt();
    if (startAt === null) {
      return;
    }
    const durationMs = scheduleDurationEnabled.checked
      ? clampNumber(scheduleDuration.value, 1, 24 * 60, 60) * 60_000
      : null;
    try {
      await invoke("schedule_run", {
        startAtMs: startAt,
        durationMs,
        profile: buildProfile(getState().selectedId),
      });
    } catch (error) {
      showError(String(error));
    }
  })();
});

scheduleCancel.addEventListener("click", () => {
  void invoke("cancel_schedule").catch((error: unknown) => showError(String(error)));
});

/** Epoch milliseconds of the next occurrence of the chosen time. */
function scheduleStartAt(): number | null {
  const value = scheduleTime.value;
  if (!value) {
    return null;
  }
  const [hours, minutes] = value.split(":").map((part) => Number.parseInt(part, 10));
  const target = new Date();
  target.setHours(hours ?? 0, minutes ?? 0, 0, 0);
  if (target.getTime() <= Date.now()) {
    target.setDate(target.getDate() + 1);
  }
  return target.getTime();
}

function setScheduleState(key: string, time = ""): void {
  dispatch({ scheduleKey: key, scheduleTime: time });
  scheduleCancel.disabled = key !== "schedule.armed";
  scheduleArm.disabled = key === "schedule.armed";
}

void listen<number>("schedule://armed", ({ payload }) => {
  const time = new Date(payload).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
  setScheduleState("schedule.armed", time);
});
void listen("schedule://fired", () => setScheduleState("schedule.fired"));
void listen("schedule://finished", () => setScheduleState("schedule.finished"));
void listen("schedule://cancelled", () => setScheduleState("schedule.cancelled"));
void listen<string>("schedule://failed", ({ payload }) => {
  setScheduleState("");
  showError(payload);
});

// ---------- engine events ----------

function showError(message: string): void {
  dispatch({ statusKey: "status.stopped", statusDetail: message });
}

// Counts engine events so a stale `get_status` snapshot cannot overwrite
// newer live state.
let engineEvents = 0;

function noteEngineEvent(): void {
  engineEvents += 1;
}

void listen("engine://started", () => {
  noteEngineEvent();
  dispatch({ running: true, statusKey: "status.running", statusDetail: "", progress: "" });
});

void listen<ProgressReport>("engine://progress", ({ payload }) => {
  noteEngineEvent();
  dispatch({
    running: true,
    statusKey: "status.running",
    progress: formatProgress(payload.clicks, payload.cps),
  });
});

void listen<RunReport>("engine://stopped", ({ payload }) => {
  noteEngineEvent();
  const reasonKey = `reason.${payload.stop_reason}`;
  dispatch({
    running: false,
    statusKey: "status.stopped",
    statusDetail: payload.error ? `${t(reasonKey)}: ${payload.error}` : t(reasonKey),
    progress: `${payload.clicks} ${t("field.clicks")}`,
  });
});

startButton.addEventListener("click", () => {
  void invoke("start_run", { profile: buildProfile(getState().selectedId) }).catch(
    (error: unknown) => showError(String(error)),
  );
});

stopButton.addEventListener("click", () => {
  void invoke("stop_run").catch((error: unknown) => showError(String(error)));
});

// ---------- bootstrap ----------

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  language: null,
  hotkey_start_stop: { vk: 0x75, ctrl: false, alt: false, shift: false, win: false, label: "F6" },
  hotkey_emergency_stop: { vk: 0x1b, ctrl: false, alt: false, shift: false, win: false, label: "Esc" },
  always_on_top: false,
};

async function bootstrap(): Promise<void> {
  let settings: AppSettings;
  try {
    settings = await invoke<AppSettings>("get_settings");
  } catch (error) {
    // A corrupted settings file must not brick the UI; defaults will
    // overwrite it on the first save.
    showError(String(error));
    settings = DEFAULT_SETTINGS;
  }
  dispatch({ settings });
  const language = settings.language ?? systemLanguage();
  setLanguage(language);
  applyTheme(settings.theme);
  applyTranslations();
  setSegmented(themeGroup, settings.theme);
  setSegmented(languageGroup, language);
  alwaysOnTop.checked = settings.always_on_top;

  try {
    autostart.checked = await invoke<boolean>("get_autostart");
  } catch (error) {
    showError(String(error));
  }

  try {
    const profiles = await invoke<ProfilesFile>("list_profiles");
    dispatch({ profiles, selectedId: profiles.selected });
    renderProfileSelect();
    const selected = profiles.profiles.find(
      (profile) => profile.id === profiles.selected,
    );
    if (selected) {
      loadProfileIntoForm(selected);
    }
  } catch (error) {
    showError(String(error));
  }

  const snapshotAt = engineEvents;
  try {
    const status = await invoke<Status>("get_status");
    const state = getState();
    if (engineEvents === snapshotAt && !state.running) {
      dispatch({
        running: status.running,
        statusKey: status.running ? "status.running" : "status.idle",
      });
    }
  } catch (error) {
    showError(String(error));
  }

  updateCps();
  render();
}

void bootstrap();
