// Shared IPC types mirroring the Rust model
// (crates/pulsar-core/src/model.rs and crates/pulsar-app/src/engine_host.rs).

export type MouseButton = "left" | "right" | "middle";

export type Position =
  | { mode: "cursor" }
  | { mode: "fixed"; x: number; y: number };

export type ClickAction =
  | { type: "click" }
  | { type: "double-click" }
  | { type: "hold"; duration_ms: number };

export type RepeatMode =
  | { mode: "forever" }
  | { mode: "cycles"; count: number }
  | { mode: "duration"; ms: number };

export interface Step {
  position: Position;
  button: MouseButton;
  action: ClickAction;
  delay_before_ms: number;
  delay_after_ms: number;
}

export interface Profile {
  id: string;
  name: string;
  steps: Step[];
  repeat: RepeatMode;
  jitter_percent: number;
  click_limit: number | null;
}

export interface Status {
  running: boolean;
}

export interface CursorPosition {
  x: number;
  y: number;
}

export interface ProgressReport {
  clicks: number;
  cps: number;
  mean_interval_ms: number | null;
  min_interval_ms: number | null;
  max_interval_ms: number | null;
}

export interface RunReport {
  stop_reason: string;
  error: string | null;
  clicks: number;
  mean_interval_ms: number | null;
  min_interval_ms: number | null;
  max_interval_ms: number | null;
  mean_cps: number | null;
  elapsed_ms: number;
  drift_ms: number;
}

export interface HotkeyBinding {
  vk: number;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  win: boolean;
  label: string;
}

export interface AppSettings {
  theme: "dark" | "light";
  language: "en" | "ru" | null;
  hotkey_start_stop: HotkeyBinding;
  hotkey_emergency_stop: HotkeyBinding;
  always_on_top: boolean;
}

export interface ProfilesFile {
  profiles: Profile[];
  selected: string | null;
}
