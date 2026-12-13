import { invoke } from "@tauri-apps/api/core";
import "./writing.css";

interface Rule {
  from: string;
  to: string;
}
interface Profile {
  name: string;
  exe: string;
  punctuation: boolean;
  fillers: boolean;
  rules: Rule[];
}
interface Writing {
  profiles: Profile[];
  active: number;
  automatic: boolean;
  assistant: boolean;
  model: string;
}

let addCorrection: ((rule: Rule) => void) | undefined;
let pending: Rule | undefined;

export function learn(from: string, to: string): void {
  if (addCorrection) addCorrection({ from, to });
  else pending = { from, to };
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  text = "",
  cls = "",
) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (cls) node.className = cls;
  return node;
}

function button(text: string, action: () => void) {
  const b = el("button", text);
  b.type = "button";
  b.onclick = action;
  return b;
}

function check(text: string, checked: boolean, update: (v: boolean) => void) {
  const label = el("label", "", "w-check");
  const input = el("input");
  input.type = "checkbox";
  input.checked = checked;
  input.onchange = () => update(input.checked);
  label.append(input, text);
  return label;
}

function field(
  text: string,
  value: string,
  limit: number,
  update: (v: string) => void,
  placeholder = "",
) {
  const label = el("label", text, "w-field");
  const input = el("input");
  input.type = "text";
  input.value = value;
  input.maxLength = limit;
  input.placeholder = placeholder;
  input.oninput = () => update(input.value);
  label.append(input);
  return label;
}

export async function initWriting(
  root: HTMLElement,
  en: boolean,
): Promise<void> {
  const t = (tr: string, english: string) => (en ? english : tr);
  addCorrection = undefined;
  let draft: Writing;
  try {
    draft = await invoke<Writing>("writing_get");
  } catch {
    root.replaceChildren(
      el(
        "p",
        t(
          "Yazım ayarları okunamadı. writing.json dosyasını kontrol edin.",
          "Could not read writing settings. Check writing.json.",
        ),
      ),
      button(t("Tekrar dene", "Retry"), () => void initWriting(root, en)),
    );
    return;
  }

  const editor = el("div", "", "w-editor");
  const profiles = el("section");
  const rules = el("section");
  const assistant = el("section");
  const footer = el("div", "", "w-bar");
  const status = el("span", "", "hint");
  status.setAttribute("role", "status");
  let selected = draft.active;
  let savedModel = draft.assistant ? draft.model : "";
  const publish = () =>
    window.dispatchEvent(
      new CustomEvent("assistant-enabled", { detail: Boolean(savedModel) }),
    );
  publish();
  const dirty = () => {
    editor.dataset.dirty = "";
    status.textContent = t("Kaydedilmedi", "Unsaved changes");
  };
  editor.addEventListener("input", dirty);
  const save = button(t("Değişiklikleri kaydet", "Save changes"), async () => {
    for (const p of draft.profiles) {
      p.exe = p.exe.trim();
      p.name = p.name.trim();
      for (const r of p.rules) r.from = r.from.trim();
    }
    draft.model = draft.model.trim();
    editor.inert = true;
    try {
      await invoke("writing_save", { writing: draft });
      delete editor.dataset.dirty;
      savedModel = draft.assistant ? draft.model : "";
      publish();
      status.textContent = t("Kaydedildi", "Saved");
      renderProfiles();
      renderRules();
      syncAssistant();
    } catch (e) {
      const errors: Record<string, string> = {
        profiles: t("Her profile bir ad verin.", "Name every profile."),
        exe: t("Benzersiz bir .exe adı girin.", "Enter a unique .exe name."),
        rules: t(
          "Boş veya yinelenen kuralları kontrol edin.",
          "Check for empty or duplicate rules.",
        ),
        model: t("Yerel bir model adı girin.", "Enter a local model name."),
        size: t("Ayarlar 512 KB sınırını aşıyor.", "Settings exceed 512 KB."),
      };
      status.textContent =
        errors[String(e)] ?? t("Kaydedilemedi", "Could not save");
    } finally {
      editor.inert = false;
    }
  });
  save.className = "primary";
  footer.append(status, save);

  function renderProfiles() {
    const p = draft.profiles[selected]!;
    const controls = el("div", "", "w-line");
    const select = el("select");
    select.setAttribute(
      "aria-label",
      t("Düzenlenecek profil", "Profile to edit"),
    );
    draft.profiles.forEach((profile, i) =>
      select.add(new Option(profile.name, String(i))),
    );
    select.selectedIndex = selected;
    select.onchange = () => {
      selected = select.selectedIndex;
      renderProfiles();
      renderRules();
    };
    select.oninput = (e) => e.stopPropagation();
    const add = button(t("+ Profil", "+ Profile"), () => {
      selected = draft.profiles.length;
      draft.profiles.push({
        name: t("Profil ", "Profile ") + (selected + 1),
        exe: "",
        punctuation: false,
        fillers: false,
        rules: [],
      });
      dirty();
      renderProfiles();
      renderRules();
    });
    add.disabled = draft.profiles.length >= 16;
    const remove = button(t("Profili sil", "Delete profile"), () => {
      draft.profiles.splice(selected, 1);
      if (selected === draft.active) draft.active = 0;
      else if (selected < draft.active) draft.active--;
      selected = draft.active;
      dirty();
      renderProfiles();
      renderRules();
    });
    remove.disabled = draft.profiles.length === 1;
    const activate = button(
      selected === draft.active
        ? t("Varsayılan", "Default")
        : t("Varsayılan yap", "Set default"),
      () => {
        draft.active = selected;
        dirty();
        renderProfiles();
      },
    );
    activate.disabled = selected === draft.active;
    controls.append(select, add, activate, remove);
    const names = el("div", "", "w-columns");
    names.append(
      field(t("Profil adı", "Profile name"), p.name, 48, (v) => {
        p.name = v;
        select.options[selected]!.text = v;
      }),
      field(
        t("Uygulama (isteğe bağlı)", "Application (optional)"),
        p.exe,
        100,
        (v) => (p.exe = v),
        "notepad.exe",
      ),
    );
    profiles.replaceChildren(
      el("h2", t("Dikte profilleri", "Dictation profiles")),
      controls,
      names,
      check(
        t("Etkin uygulamaya göre profil seç", "Select profile by active app"),
        draft.automatic,
        (v) => (draft.automatic = v),
      ),
      el(
        "p",
        t(
          "Otomatik seçim kapalıysa veya uygulama eşleşmezse varsayılan profil kullanılır.",
          "The default profile applies when automatic selection is off or no application matches.",
        ),
        "hint",
      ),
      check(
        t(
          "Türkçe noktalama komutlarını uygula",
          "Use Turkish punctuation commands",
        ),
        p.punctuation,
        (v) => (p.punctuation = v),
      ),
      el(
        "p",
        "“virgül” → ,  ·  “soru işareti” → ?  ·  “yeni satır” → ↵  ·  “yeni paragraf” → ¶",
        "hint",
      ),
      check(
        t(
          "“ııı”, “eee” gibi duraksamaları kaldır",
          "Remove Turkish fillers like “ııı”, “eee”",
        ),
        p.fillers,
        (v) => (p.fillers = v),
      ),
    );
  }

  function renderRules() {
    const list = draft.profiles[selected]!.rules;
    const add = button(t("+ Kural ekle", "+ Add rule"), () =>
      addCorrection?.({ from: "", to: "" }),
    );
    add.disabled = list.length >= 128;
    const title = el("div", "", "w-line");
    title.append(
      el("h2", t("Düzeltmeler ve hazır metinler", "Corrections and snippets")),
      add,
    );
    rules.replaceChildren(
      title,
      el(
        "p",
        t(
          "Örneğin “imzam” dediğinizde tam imzanız yazılsın. Yalnızca kaydettiğiniz kurallar uygulanır.",
          "Say “my signature” to insert a full signature. Only saved rules apply.",
        ),
        "hint",
      ),
    );
    list.forEach((r, i) => {
      const row = el("div", "", "w-rule");
      const replace = el("textarea");
      replace.rows = 2;
      replace.maxLength = 4096;
      replace.value = r.to;
      replace.placeholder = t("Yazılacak metin", "Insert text");
      replace.setAttribute("aria-label", replace.placeholder);
      replace.oninput = () => (r.to = replace.value);
      row.append(
        field(t("Söylenen", "Spoken"), r.from, 256, (v) => (r.from = v)),
        replace,
        button(t("Sil", "Remove"), () => {
          list.splice(i, 1);
          dirty();
          renderRules();
        }),
      );
      rules.append(row);
    });
  }
  addCorrection = (rule) => {
    const list = draft.profiles[selected]!.rules;
    if (list.length >= 128) {
      status.textContent = t(
        "Profil başına en fazla 128 kural.",
        "Up to 128 rules per profile.",
      );
      return;
    }
    list.push(rule);
    dirty();
    renderRules();
    const row = rules.lastElementChild;
    requestAnimationFrame(() =>
      row?.querySelector(rule.from ? "textarea" : "input")?.focus(),
    );
  };

  const text = el("textarea");
  text.rows = 4;
  text.maxLength = 12000;
  text.placeholder = t(
    "Düzenlenecek metni buraya yapıştırın",
    "Paste text to edit",
  );
  text.setAttribute("aria-label", text.placeholder);
  text.oninput = (e) => e.stopPropagation();
  const task = el("select");
  task.setAttribute("aria-label", t("İşlem", "Action"));
  task.oninput = (e) => e.stopPropagation();
  task.add(new Option(t("Yeniden yaz", "Rewrite"), "rewrite"));
  task.add(new Option(t("Özetle", "Summarize"), "summary"));
  task.add(new Option(t("İngilizceye çevir", "Translate to English"), "en"));
  task.add(new Option(t("Türkçeye çevir", "Translate to Turkish"), "tr"));
  const result = el("textarea");
  result.rows = 5;
  result.readOnly = true;
  result.hidden = true;
  result.setAttribute("aria-label", t("Sonuç", "Result"));
  const notice = el("span", "", "hint");
  notice.setAttribute("role", "status");
  const tools = el("div", "", "w-line");
  let busy = false;
  const run = button(t("Uygula", "Run"), async () => {
    if (!text.value.trim()) {
      text.focus();
      return;
    }
    busy = true;
    syncAssistant();
    result.hidden = true;
    notice.textContent = t("İşleniyor…", "Working…");
    try {
      result.value = await invoke<string>("writing_assist", {
        text: text.value,
        task: task.value,
      });
      result.hidden = false;
      notice.textContent = t(
        "Sonucu kullanmadan önce kontrol edin.",
        "Review the result before using it.",
      );
    } catch {
      notice.textContent = t(
        "Yerel model yanıt vermedi. Özgün metin korundu.",
        "Local model unavailable. Original text preserved.",
      );
    } finally {
      busy = false;
      syncAssistant();
    }
  });
  function syncAssistant() {
    run.disabled = busy || !draft.assistant || savedModel !== draft.model;
    text.readOnly = busy;
    task.disabled = busy;
  }
  tools.append(task, run, notice);
  assistant.append(
    el("h2", t("Yerel yazım yardımcısı", "Local writing assistant")),
    check(
      t("Ollama yardımını etkinleştir", "Enable Ollama assistance"),
      draft.assistant,
      (v) => {
        draft.assistant = v;
        syncAssistant();
        dirty();
      },
    ),
    el(
      "p",
      t(
        "Önce ayarları kaydedin. Yalnızca Uygula’ya bastığınızda aşağıdaki metin bu bilgisayardaki Ollama’ya gönderilir. Kurulu bir yerel model gerekir.",
        "Save settings first. Only Run sends the text below to Ollama on this PC. Requires an installed local model.",
      ),
      "hint",
    ),
    field(t("Yerel model", "Local model"), draft.model, 100, (v) => {
      draft.model = v;
      syncAssistant();
    }),
    text,
    tools,
    result,
  );
  syncAssistant();
  renderProfiles();
  renderRules();
  editor.append(profiles, rules, assistant, footer);
  root.replaceChildren(editor);
  if (pending) {
    addCorrection(pending);
    pending = undefined;
  }
}
