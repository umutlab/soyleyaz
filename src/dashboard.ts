import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { byId } from "./dom";
import { formatTime, type UiState } from "./logic";
import type { AppInfo, Settings } from "./ipc";
import { t } from "./i18n";

let active = "home";
let state: UiState = "idle";
let started = 0;
let ready = false;
let en = false;
let preview = false;
let storedCount = 0;
let previous = "";
// The user changed the text in the box; new dictations must not replace it.
let edited = false;
const text = (tr: string, english: string) => (en ? english : tr);
const latest = () => byId<HTMLTextAreaElement>("latest");
const record = () => byId<HTMLButtonElement>("record");

export function navigate(page: string) {
  active = page;
  for (const node of document.querySelectorAll<HTMLElement>(".page"))
    node.hidden = node.id !== page;
  for (const button of document.querySelectorAll<HTMLButtonElement>(
    "nav button",
  )) {
    if (button.dataset.go === page) {
      button.setAttribute("aria-current", "page");
      byId("title").textContent = button.textContent;
    } else button.removeAttribute("aria-current");
  }
  document.querySelector("main")!.scrollTop = 0;
  byId("title").focus({ preventScroll: true });
}

function displayState() {
  byId("studio").dataset.state = state;
  const listening = state === "listening";
  byId("cancel-record").hidden = !listening;
  record().disabled = state === "transcribing" || state === "paused";
  // Outside the live region, so a screen reader does not read every second aloud.
  byId("rec-time").textContent = listening
    ? " · " + formatTime((Date.now() - started) / 1000)
    : "";
  const label = listening
    ? text("Kaydı bitir", "Stop recording")
    : state === "transcribing"
      ? text("Yazıya çevriliyor…", "Transcribing…")
      : state === "paused"
        ? text("Sistem tepsisinden devam ettir", "Resume from the tray")
        : ready
          ? text("Konuşmaya başla", "Start dictating")
          : text("Model indir", "Download a model");
  if (byId("rec-label").textContent !== label)
    byId("rec-label").textContent = label;
}

export function dashboard(settings: Settings, available: boolean) {
  en = settings.ui_language === "en";
  ready = available;
  for (const node of document.querySelectorAll<HTMLElement>("[data-label]"))
    node.textContent = node.dataset.label!.split("|")[Number(en)]!;
  byId("title").textContent =
    document.querySelector('[aria-current="page"]')?.textContent ?? "";
  byId("health").classList.toggle("ready", ready);
  byId("health").textContent = ready
    ? settings.model === "small"
      ? "Small"
      : "Large v3 Turbo"
    : text("Model gerekli", "Model required");
  byId("keys").textContent = settings.shortcut.split("+").join(" + ");
  const select = byId<HTMLSelectElement>("quick-language");
  select.replaceChildren(
    ...Array.from(
      byId<HTMLSelectElement>("language").options,
      (o) => new Option(o.text, o.value),
    ),
  );
  select.value = settings.language;
  byId("device").textContent =
    settings.microphone ?? text("Varsayılan mikrofon", "Default microphone");
  byId("back-setup").hidden = settings.onboarded;
  latest().placeholder = text(
    "Mikrofona tıkla ve konuş. Metnini burada düzenleyebilirsin.",
    "Your recording will appear here as text.",
  );
  displayState();
}

/** Catches up with what happened before the page was listening. */
export function catchUp(info: Pick<AppInfo, "paused" | "processor">) {
  byId("processor").textContent = info.processor;
  if (!info.paused) return;
  state = "paused";
  displayState();
}

export const busy = () => state === "listening" || state === "transcribing";

let revision = 0;

function forgetTranslation() {
  revision++;
  byId("translation").hidden = true;
  byId<HTMLTextAreaElement>("translated").value = "";
}

async function translatePreview(textValue: string) {
  const task = byId<HTMLSelectElement>("translate").value;
  if (!task || byId("auto-wrap").hidden) return;
  const current = revision;
  byId("translation").hidden = false;
  byId("translation-status").textContent = text("Çevriliyor…", "Translating…");
  byId("copy-translation").hidden = byId("translated").hidden = true;
  try {
    const value = await invoke<string>("writing_assist", {
      text: textValue,
      task,
    });
    if (revision !== current) return;
    byId<HTMLTextAreaElement>("translated").value = value;
    byId("translation-status").textContent = text(
      "Yerel çeviri",
      "Local translation",
    );
    byId("copy-translation").hidden = byId("translated").hidden = false;
  } catch {
    if (revision === current)
      byId("translation-status").textContent = text(
        "Çeviri yapılamadı. Yerel modeli kontrol et.",
        "Translation failed. Check the local model.",
      );
  }
}

function setLatest(value: string) {
  forgetTranslation();
  edited = false;
  latest().value = value;
  byId<HTMLButtonElement>("copy").disabled = !value.trim();
}

export function updateLatest(value: string, count: number, words: number) {
  // Erasing the history also erases what is on screen.
  const erased = !count && storedCount > 0;
  storedCount = count;
  if (!preview && (erased || (!edited && previous !== value))) setLatest(value);
  previous = value;
  preview = false;
  byId("counts").textContent =
    count +
    text(" kayıt · ", " entries · ") +
    words +
    text(" kelime", " words");
}

export async function bindDashboard(
  onLeave: () => void,
  error: (e: unknown) => void,
  first: boolean,
) {
  for (const node of document.querySelectorAll<HTMLButtonElement>("[data-go]"))
    node.onclick = () => {
      onLeave();
      navigate(node.dataset.go!);
    };
  const wave = document.querySelector(".signal")!;
  const bars = Array.from({ length: 83 }, (_, i) => {
    const bar = document.createElement("i");
    const distance = Math.abs(i - 41);
    bar.style.height =
      4 +
      Math.sin(i * 1.8) ** 2 *
        (25 + 48 * Math.sin(distance * 0.23) ** 2) *
        (1 - distance / 48) +
      "px";
    wave.append(bar);
    return bar;
  });
  const toggle = (cancel: boolean) => {
    if (!ready && state === "idle") return navigate("models");
    byId("error").textContent = "";
    void invoke("preview_record", { cancel }).catch(error);
  };
  record().onclick = () => toggle(false);
  byId("cancel-record").onclick = () => toggle(true);
  latest().oninput = () => {
    forgetTranslation();
    edited = Boolean(latest().value.trim());
    byId<HTMLButtonElement>("copy").disabled = !edited;
  };
  byId("copy").onclick = async () => {
    try {
      await invoke("copy_preview", { text: latest().value });
      byId("copy").textContent = t("copied", en ? "en" : "tr");
      setTimeout(
        () => (byId("copy").textContent = t("copy", en ? "en" : "tr")),
        1400,
      );
    } catch {
      error("copy-failed");
    }
  };
  await listen<{ state: UiState }>("ui-state", ({ payload }) => {
    state = payload.state;
    if (state === "listening") started = Date.now();
    else bars.forEach((bar) => (bar.style.transform = ""));
    displayState();
  });
  await listen<string>("device-type", ({ payload }) => {
    byId("processor").textContent = payload;
  });
  await listen<number>("record-level", ({ payload }) => {
    if (active === "home")
      bars.forEach(
        (bar, i) =>
          (bar.style.transform =
            "scaleY(" +
            (0.4 +
              Math.min(payload * 11, 1) *
                (1 + Math.sin(i + Date.now() / 180) ** 2)) +
            ")"),
      );
  });
  window.addEventListener("assistant-enabled", (e) => {
    const enabled = (e as CustomEvent<boolean>).detail;
    byId("auto-wrap").hidden = !enabled;
    // Saving other writing settings must not switch translation off.
    if (enabled) return;
    byId<HTMLSelectElement>("translate").value = "";
    forgetTranslation();
  });
  byId("translate").onchange = forgetTranslation;
  byId("copy-translation").onclick = () =>
    void invoke("copy_preview", {
      text: byId<HTMLTextAreaElement>("translated").value,
    }).catch(error);
  await listen<[string, boolean]>(
    "preview-result",
    ({ payload: [value, fromButton] }) => {
      preview = true;
      setLatest(value);
      if (fromButton) void translatePreview(value);
    },
  );
  await listen("settings-hidden", () => {
    if (!storedCount) setLatest("");
  });
  setInterval(() => {
    if (state === "listening") displayState();
  }, 500);
  navigate(first ? "models" : "home");
}
