// One small reducer store for the app-wide state.

import type { AppSettings, ProfilesFile } from "./api";

/** Live and final numbers of the current or last run. */
export interface StatsState {
  clicks: number;
  meanIntervalMs: number | null;
  cps: number | null;
  driftMs: number | null;
}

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
  stats: StatsState;
  /** i18n key of the schedule status line. */
  scheduleKey: string;
  /** `{time}` placeholder for the schedule status line. */
  scheduleTime: string;
}

const initialStats: StatsState = {
  clicks: 0,
  meanIntervalMs: null,
  cps: null,
  driftMs: null,
};

const initial: AppState = {
  settings: null,
  profiles: { profiles: [], selected: null },
  selectedId: null,
  running: false,
  statusKey: "status.idle",
  statusDetail: "",
  progress: "",
  stats: initialStats,
  scheduleKey: "",
  scheduleTime: "",
};

let state: AppState = initial;
const listeners = new Set<() => void>();

export function getState(): AppState {
  return state;
}

/** State update: either a patch object or a pure reducer function. */
export type StateUpdate =
  | Partial<AppState>
  | ((current: AppState) => AppState);

/** Apply `update` to the state and notify every subscriber. */
export function dispatch(update: StateUpdate): void {
  state =
    typeof update === "function"
      ? update(state)
      : { ...state, ...update };
  for (const listener of listeners) {
    listener();
  }
}

export function subscribe(listener: () => void): void {
  listeners.add(listener);
}
