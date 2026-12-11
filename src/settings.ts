import { listen } from "@tauri-apps/api/event";
import "./styles.css";
import { byId } from "./dom";
import { renderHistory } from "./history";
import { renderUpdate } from "./updates";
import { isKey, t, type Key } from "./i18n";
import { api, type ModelId, type ModelStatus, type Settings } from "./ipc";
import { canFinishSetup, serial, shortcutFrom, type CheckState } from "./logic";

let settings: Settings;
let models: ModelStatus[] = [];
let downloading: ModelId | null = null;
let testingMic = false;
let capturing = false;
let draft = false;
let checked: CheckState = null;
let dictionaryTimer: number | undefined;
const DICTIONARY_SAVE_MS = 400;

const tr = (key: Key) => t(key, settings.ui_language);

function showError(error: unknown) {
  byId("error").textContent = isKey(error) ? tr(error) : String(error);
}

const queue = serial();

/** Saves a changed copy; on failure the previous values stay on screen. */
function save(change: Partial<Settings>) {
  // Built inside the queue so it includes whatever was saved just before.
  return queue(async () => {
    const next = { ...settings, ...change };
    try {
      await api.setSettings(next);
      settings = next;
      if (change.dictionary === byId<HTMLTextAreaElement>("dictionary").value) draft = false;
      byId("error").textContent = "";
    } catch (error) {
      showError(error);
    }
    render();
  });
}

/** Saves typed words without waiting for the box to lose focus. */
function saveDictionary() {
  window.clearTimeout(dictionaryTimer);
  if (draft) void save({ dictionary: byId<HTMLTextAreaElement>("dictionary").value });
}

function renderTexts() {
  document.documentElement.lang = settings.ui_language;
  document.documentElement.dataset.theme = settings.theme;
  for (const node of document.querySelectorAll<HTMLElement>("[data-i18n]"))
    node.textContent = tr(node.dataset.i18n as Key);
  for (const node of document.querySelectorAll<HTMLElement>("[data-i18n-label]"))
    node.setAttribute("aria-label", tr(node.dataset.i18nLabel as Key));
}

function renderModels() {
  for (const row of document.querySelectorAll<HTMLElement>("[data-model]")) {
    const model = models.find((m) => m.id === row.dataset.model);
    if (!model) continue;
    const size = `${Math.round(model.bytes / 1_000_000)} MB`;
    const status = model.downloaded ? ` · ${tr("downloaded")}` : "";
    row.querySelector(".hint")!.textContent = `${size}${status}`;
    row.querySelector<HTMLInputElement>("input")!.checked = settings.model === model.id;
    const button = row.querySelector("button")!;
    const busy = downloading === model.id;
    button.textContent = tr(busy ? "cancel" : model.downloaded ? "delete" : "download");
    button.disabled = downloading !== null && !busy;
  }
  byId("download-progress").hidden = downloading === null;
}

function render() {
  renderTexts();
  renderModels();
  byId<HTMLInputElement>("autostart").checked = settings.autostart;
  byId<HTMLInputElement>("unload_when_idle").checked = settings.unload_when_idle;
  byId<HTMLInputElement>("sounds").checked = settings.sounds;
  byId<HTMLInputElement>("check_updates").checked = settings.check_updates;
  // Unsaved typing, including after a failed save, is never overwritten.
  if (!draft) byId<HTMLTextAreaElement>("dictionary").value = settings.dictionary;
  byId<HTMLSelectElement>("language").value = settings.language;
  byId<HTMLSelectElement>("ui_language").value = settings.ui_language;
  byId<HTMLSelectElement>("theme").value = settings.theme;
  byId<HTMLSelectElement>("microphone").value = settings.microphone ?? "";
  byId("shortcut-value").textContent = capturing ? tr("pressKeys") : settings.shortcut;
  byId("shortcut-change").textContent = tr(capturing ? "cancel" : "changeShortcut");
  byId("mic-test").textContent = tr(testingMic ? "stopTest" : "testMic");
  byId("setup").hidden = settings.onboarded;
  byId<HTMLButtonElement>("finish").disabled = !canFinishSetup(models, settings.model);
}

async function refreshHistory() {
  renderHistory(await api.getHistory(), settings.ui_language, showError);
}

async function refreshUpdate() {
  renderUpdate(await api.getUpdate(), settings.ui_language, checked);
}

async function refreshModels() {
  models = await api.modelStatus();
  render();
}

async function renderMicrophones() {
  const names = await api.listMicrophones();
  const saved = settings.microphone;
  const all = saved && !names.includes(saved) ? [...names, saved] : names;
  const fallback = new Option(tr("defaultMicrophone"), "");
  byId<HTMLSelectElement>("microphone").replaceChildren(
    fallback,
    ...all.map((name) => new Option(name, name)),
  );
}

async function modelAction(id: ModelId) {
  const model = models.find((m) => m.id === id);
  try {
    if (downloading === id) return await api.cancelDownload();
    if (model?.downloaded) {
      await api.deleteModel(id);
    } else {
      downloading = id;
      byId<HTMLProgressElement>("download-progress").value = 0;
      render();
      await api.downloadModel(id);
    }
  } catch (error) {
    downloading = null;
    showError(error);
  }
  await refreshModels();
}

async function toggleMicTest() {
  try {
    if (testingMic) await api.micTestStop();
    else await api.micTestStart();
    testingMic = !testingMic;
  } catch (error) {
    showError(error);
  }
  if (!testingMic) byId<HTMLProgressElement>("mic-level").value = 0;
  render();
}

async function setCapturing(on: boolean) {
  capturing = on;
  // While capturing, the global shortcut must not swallow the keys.
  await api.suspendShortcut(on);
  render();
}

async function onKeyDown(event: KeyboardEvent) {
  if (!capturing) return;
  event.preventDefault();
  if (event.code === "Escape") return setCapturing(false);
  const shortcut = shortcutFrom(event);
  if (!shortcut) return;
  await setCapturing(false);
  await save({ shortcut });
}

function bindControls() {
  for (const id of ["autostart", "unload_when_idle", "sounds", "check_updates"] as const)
    byId<HTMLInputElement>(id).addEventListener("change", (e) =>
      save({ [id]: (e.target as HTMLInputElement).checked }),
    );
  for (const id of ["language", "ui_language", "theme"] as const)
    byId<HTMLSelectElement>(id).addEventListener("change", async (e) => {
      await save({ [id]: (e.target as HTMLSelectElement).value });
      if (id !== "ui_language") return;
      await renderMicrophones().then(render);
      await refreshHistory();
      await refreshUpdate();
    });
  byId<HTMLSelectElement>("microphone").addEventListener("change", async (e) => {
    if (testingMic) await toggleMicTest();
    await save({ microphone: (e.target as HTMLSelectElement).value || null });
  });
  for (const row of document.querySelectorAll<HTMLElement>("[data-model]")) {
    const id = row.dataset.model as ModelId;
    row.querySelector("input")!.addEventListener("change", () => save({ model: id }));
    row.querySelector("button")!.addEventListener("click", () => modelAction(id));
  }
  const dictionary = byId<HTMLTextAreaElement>("dictionary");
  dictionary.addEventListener("input", () => {
    draft = true;
    window.clearTimeout(dictionaryTimer);
    dictionaryTimer = window.setTimeout(saveDictionary, DICTIONARY_SAVE_MS);
  });
  dictionary.addEventListener("blur", saveDictionary);
  byId("history-clear").addEventListener("click", async () => {
    await api.clearHistory();
    await refreshHistory();
  });
  byId("update-check").addEventListener("click", async () => {
    checked = "updateChecking";
    try {
      await refreshUpdate();
      await api.checkUpdate();
    } catch (error) {
      checked = null;
      showError(error);
      await refreshUpdate();
    }
  });
  byId("update-open").addEventListener("click", () => api.openUpdate().catch(showError));
  byId("mic-test").addEventListener("click", toggleMicTest);
  byId("shortcut-change").addEventListener("click", () => setCapturing(!capturing));
  byId("finish").addEventListener("click", () => save({ onboarded: true }));
  window.addEventListener("keydown", onKeyDown);
  // Hiding the window must not leave the microphone open or the shortcut off.
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) return void renderMicrophones().then(render);
    if (testingMic) void toggleMicTest();
    if (capturing) void setCapturing(false);
  });
  window.addEventListener("blur", () => {
    if (capturing) void setCapturing(false);
  });
}

async function bindEvents() {
  await listen<number>("mic-level", ({ payload }) => {
    // Speech RMS is small; scale it so normal talking fills most of the bar.
    if (testingMic) byId<HTMLProgressElement>("mic-level").value = Math.min(1, payload * 8);
  });
  await listen<[number, number]>("download-progress", ({ payload: [done, total] }) => {
    byId<HTMLProgressElement>("download-progress").value = done / total;
  });
  await listen<[boolean, boolean]>("download-done", async ({ payload: [ok, cancelled] }) => {
    downloading = null;
    if (!ok && !cancelled) showError("download-failed");
    await refreshModels();
  });
  await listen("history-changed", refreshHistory);
  // A damaged model was set aside; offer the download again.
  await listen("models-changed", refreshModels);
  // A completed check, manual or daily, makes an old failure message wrong.
  await listen("update-changed", async () => {
    checked = null;
    await refreshUpdate();
  });
  await listen<"found" | "latest" | "failed">("update-checked", async ({ payload }) => {
    checked = payload === "failed" ? "updateFailed" : payload === "latest" ? "updateLatest" : null;
    await refreshUpdate();
  });
  await listen<string>("notice", ({ payload }) => {
    // Has its own section; it is not an error.
    if (payload !== "update-available") showError(payload);
  });
  // The window was closed: the backend already stopped the microphone.
  await listen("settings-hidden", () => {
    saveDictionary();
    checked = null;
    testingMic = false;
    capturing = false;
    byId<HTMLProgressElement>("mic-level").value = 0;
    render();
  });
}

async function start() {
  settings = await api.getSettings();
  await bindEvents();
  await renderMicrophones();
  bindControls();
  const info = await api.appInfo();
  await refreshModels();
  await refreshHistory();
  await refreshUpdate();
  const pending = await api.takeNotice();
  if (pending) showError(pending);
  const edition = info.portable ? ` · ${tr("portable")}` : "";
  byId("app-info").textContent = `${tr("version")} ${info.version}${edition}`;
}

start().catch((error) => {
  byId("error").textContent = String(error);
});
