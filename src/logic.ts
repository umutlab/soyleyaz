import { t, type Key, type Lang } from "./i18n";
import type { ModelId, ModelStatus } from "./ipc";

type KeyChord = Pick<KeyboardEvent, "ctrlKey" | "shiftKey" | "altKey" | "metaKey" | "code"> & {
  keyCode?: number;
};

const NAMED_KEYS = ["Space", "Insert", "Home", "End", "PageUp", "PageDown"];

/** A shortcut string the app can register, or null if it would be unusable. */
export type CheckState = "updateChecking" | "updateFailed" | "updateLatest" | null;

/** Which line to show; a running or failed check outranks an older result. */
export function updateMessage(configured: boolean, found: boolean, checked: CheckState) {
  if (!configured) return "updateUnavailable";
  if (checked === "updateChecking" || checked === "updateFailed") return checked;
  return found ? "update-available" : checked;
}

/** Runs async tasks one after another, so a slow one cannot be overtaken. */
export function serial() {
  let tail: Promise<unknown> = Promise.resolve();
  return <T>(task: () => Promise<T>): Promise<T> => {
    const result = tail.then(task);
    tail = result.catch(() => {});
    return result;
  };
}

export function shortcutFrom(e: KeyChord): string | null {
  const isFunctionKey = /^F([1-9]|1\d|2[0-4])$/.test(e.code);
  // Windows registers what the layout prints on the key, not its position, and only
  // `keyCode` knows that: on a Turkish F keyboard the F key has the code "KeyQ".
  const virtual = e.keyCode && e.keyCode !== 229 ? String.fromCharCode(e.keyCode) : null;
  const byPosition = /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code);
  const letter = byPosition && (virtual ?? byPosition[1] ?? byPosition[2] ?? "");
  const key =
    (letter && /^[A-Z0-9]$/.test(letter) ? letter : null) ??
    (isFunctionKey || NAMED_KEYS.includes(e.code) ? e.code : null);
  // Without Ctrl, Alt or Win the shortcut would swallow ordinary typing.
  if (!key || (!isFunctionKey && !e.ctrlKey && !e.altKey && !e.metaKey)) return null;
  const ctrlOnly = e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
  if (ctrlOnly && ["A", "C", "V", "X", "Z"].includes(key)) return null;
  const modifiers = [
    e.ctrlKey && "Ctrl",
    e.altKey && "Alt",
    e.shiftKey && "Shift",
    e.metaKey && "Super",
  ].filter((m): m is string => Boolean(m));
  return [...modifiers, key].join("+");
}

export function formatTime(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

export type UiState = "idle" | "listening" | "transcribing" | "paused";

export function overlayView(state: UiState, notice: Key | null, seconds: number, lang: Lang) {
  if (notice) return { mode: "notice", label: t(notice, lang), time: "" };
  const label = state === "listening" || state === "transcribing" ? t(state, lang) : "";
  return { mode: state, label, time: state === "listening" ? formatTime(seconds) : "" };
}

/** A finished download is selected when the chosen model is not on this PC. */
export const shouldSelect = (
  status: ModelStatus[],
  selected: ModelId,
  downloaded: ModelId,
): boolean => canFinishSetup(status, downloaded) && !canFinishSetup(status, selected);

export const canFinishSetup = (status: ModelStatus[], selected: ModelId): boolean =>
  status.some((m) => m.id === selected && m.downloaded);
