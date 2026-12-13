import { listen } from "@tauri-apps/api/event";
import "./overlay.css";
import { byId } from "./dom";
import { isKey, type Key, type Lang } from "./i18n";
import { overlayView, type UiState } from "./logic";

const NOTICE_MS = 4000;
const BAR_WEIGHTS = [0.4, 0.67, 0.95, 0.62, 1, 0.76, 0.53, 0.84, 0.41];

let state: UiState = "idle";
let notice: Key | null = null;
let lang: Lang = "tr";
let startedAt = 0;
let noticeTimer: number | undefined;

function render() {
  const view = overlayView(state, notice, (Date.now() - startedAt) / 1000, lang);
  byId("pill").dataset.mode = view.mode;
  byId("label").textContent = view.label;
  byId("time").textContent = view.time;
}

function showLevel(level: number) {
  const strength = Math.min(1, level * 8);
  document.querySelectorAll<HTMLElement>("#bars i").forEach((bar, i) => {
    bar.style.transform = `scaleY(${0.2 + 0.8 * strength * (BAR_WEIGHTS[i] ?? 1)})`;
  });
}

async function start() {
  await listen<{ state: UiState }>("ui-state", ({ payload }) => {
    if (payload.state === "listening") {
      startedAt = Date.now();
      notice = null;
      showLevel(0);
    }
    state = payload.state;
    render();
  });
  await listen<string>("notice", ({ payload }) => {
    if (!isKey(payload)) return;
    notice = payload;
    window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice = null;
      render();
    }, NOTICE_MS);
    render();
  });
  await listen<Lang>("ui-language", ({ payload }) => {
    lang = payload;
    render();
  });
  await listen<number>("mic-level", ({ payload }) => showLevel(payload));
  window.setInterval(() => state === "listening" && render(), 250);
  render();
}

void start();
