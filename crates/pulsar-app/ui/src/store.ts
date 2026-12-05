// One small reducer store for the app-wide state.

import type { AppSettings, ProfilesFile } from "./api";

export interface AppState {
  settings: AppSettings | null;
  profiles: ProfilesFile;
  selectedId: string | null;
  running: boolean;
  /** i18n key of the footer status line. */
  statusKey: string;
  /** Extra text appended to the status line (errors, details). */
  statusDetail: string;
  progress: string;
  /** i18n key of the schedule status line. */
  scheduleKey: string;
  /** `{time}` placeholder for the schedule status line. */
  scheduleTime: string;
}

const initial: AppState = {
  settings: null,
  profiles: { profiles: [], selected: null },
  selectedId: null,
  running: false,
  statusKey: "status.idle",
  statusDetail: "",
  progress: "",
  scheduleKey: "",
  scheduleTime: "",
};

let state: AppState = initial;
const listeners = new Set<() => void>();

export function getState(): AppState {
  return state;
}

/** Merge `patch` into the state and notify every subscriber. */
export function dispatch(patch: Partial<AppState>): void {
  state = { ...state, ...patch };
  for (const listener of listeners) {
    listener();
  }
}

export function subscribe(listener: () => void): void {
  listeners.add(listener);
}
