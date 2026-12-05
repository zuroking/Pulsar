import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { ProgressReport } from "./api";
import { formatProgress } from "./format";

const stats = document.getElementById("hud-stats");
const stop = document.getElementById("hud-stop");

void listen<ProgressReport>("engine://progress", ({ payload }) => {
  if (stats) {
    stats.textContent = formatProgress(payload.clicks, payload.cps);
  }
});

void listen("engine://started", () => {
  if (stats) {
    stats.textContent = formatProgress(0, 0);
  }
});

stop?.addEventListener("click", () => {
  void invoke("stop_run");
});
