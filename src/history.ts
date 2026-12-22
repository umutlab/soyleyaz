import { invoke } from "@tauri-apps/api/core";
import "./history.css";

type Mode = "session" | "off" | "encrypted";
interface Entry {
  id: number;
  created: number;
  text: string;
  favorite: boolean;
}
interface HistoryState {
  entries: Entry[];
  mode: Mode;
  locked: boolean;
  unsaved: boolean;
}

export function matchesHistory(text: string, query: string) {
  const needle = query.trim();
  return ["tr", "en"].some((lang) =>
    text.toLocaleLowerCase(lang).includes(needle.toLocaleLowerCase(lang)),
  );
}

function words(text: string) {
  return text.match(/\S+/gu) ?? [];
}

// Suggest only the changed phrase. Nothing goes into the dictionary automatically.
export function correction(previous: string, current: string) {
  const a = words(previous);
  const b = words(current);
  let start = 0;
  while (start < a.length && a[start] === b[start]) start++;
  let i = a.length;
  let j = b.length;
  while (i > start && j > start && a[i - 1] === b[j - 1]) {
    i--;
    j--;
  }
  const from = a.slice(start, i).join(" ");
  const to = b.slice(start, j).join(" ");
  return from && to && from.length <= 100 && to.length <= 100
    ? { from, to }
    : null;
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  text = "",
  style = "",
) {
  const el = document.createElement(tag);
  el.textContent = text;
  el.className = style;
  return el;
}

function action(label: string, click: () => void, style = "") {
  const button = element("button", label, style);
  button.type = "button";
  button.onclick = click;
  return button;
}

let refresh = async () => {};
export function refreshHistoryPage() {
  return refresh();
}

export async function initHistoryPage(
  root: HTMLElement,
  en: boolean,
  onLearn: (from: string, to: string) => void,
  onLatest: (text: string, count: number, words: number) => void,
): Promise<void> {
  const t = (tr: string, english: string) => (en ? english : tr);
  const date = new Intl.DateTimeFormat(en ? "en-US" : "tr-TR", {
    dateStyle: "medium",
    timeStyle: "short",
  });
  const privacy = element("div", "", "hist-bar");
  const mode = element("select");
  const storage = t("Geçmiş saklama", "History retention");
  mode.setAttribute("aria-label", storage);
  mode.add(new Option(t("Yalnızca bu oturum", "This session only"), "session"));
  mode.add(new Option(t("Kapalı", "Off"), "off"));
  mode.add(
    new Option(t("Şifreli • Windows", "Encrypted • Windows"), "encrypted"),
  );
  mode.disabled = true;
  const clear = action(
    t("Tümünü sil", "Clear all"),
    () => {
      confirmChange(
        t(
          "Favoriler dahil tüm geçmiş silinsin mi?",
          "Delete all history including favorites?",
        ),
        () => invoke("clear_history"),
      );
    },
    "hist-danger",
  );
  clear.hidden = true;
  privacy.append(element("strong", storage), mode, clear);
  const hint = element("p", "", "hist-sub");
  const stats = element("p", "", "hist-sub");
  const message = element("div", "", "hist-danger");
  message.setAttribute("role", "alert");
  const tools = element("div", "", "hist-bar");
  const search = element("input");
  search.type = "search";
  search.autocomplete = "off";
  search.placeholder = t("Geçmişte ara", "Search history");
  search.setAttribute("aria-label", search.placeholder);
  search.oninput = render;
  const favorites = action(t("★ Favoriler", "★ Favorites"), () => {
    favorites.setAttribute(
      "aria-pressed",
      String(favorites.getAttribute("aria-pressed") !== "true"),
    );
    render();
  });
  favorites.setAttribute("aria-pressed", "false");
  tools.append(search, favorites);
  const list = element("ul");
  const dialog = element("dialog");
  const cancel = () => action(t("Vazgeç", "Cancel"), () => dialog.close());
  dialog.onclose = () => dialog.replaceChildren();
  root.replaceChildren(privacy, hint, message, tools, stats, list, dialog);

  let state: HistoryState;
  let revision = 0;
  function error() {
    message.textContent = t(
      "İşlem tamamlanamadı. Lütfen tekrar deneyin.",
      "Could not complete the action. Please try again.",
    );
  }

  async function save(job: () => Promise<unknown>, after?: () => void) {
    const buttons = dialog.querySelectorAll("button");
    buttons.forEach((button) => (button.disabled = true));
    try {
      await job();
      dialog.close();
      message.textContent = "";
      await reload();
      after?.();
    } catch {
      buttons.forEach((button) => (button.disabled = false));
      if (dialog.open) {
        dialog.querySelector("[role=alert]")?.remove();
        const warning = element(
          "p",
          t("Değişiklik kaydedilemedi.", "Could not save changes."),
          "hist-danger",
        );
        warning.setAttribute("role", "alert");
        dialog.append(warning);
      } else error();
    }
  }

  function confirmChange(question: string, job: () => Promise<unknown>) {
    const actions = element("div", "", "hist-bar");
    actions.append(
      cancel(),
      action(t("Onayla", "Confirm"), () => save(job), "hist-primary"),
    );
    dialog.replaceChildren(element("p", question), actions);
    dialog.showModal();
  }

  mode.onchange = () => {
    const next = mode.value;
    mode.value = state.mode;
    const question =
      next === "off"
        ? t(
            "Tüm geçmiş silinsin ve yeni metinlerin kaydı durdurulsun mu?",
            "Erase all history and stop keeping new dictations?",
          )
        : next === "encrypted"
          ? t(
              "Mevcut ve yeni metinler bu bilgisayarda Windows hesabınızla şifrelenerek saklansın mı?",
              "Keep current and future dictations on this PC encrypted with your Windows account?",
            )
          : t(
              "Varsa diskteki geçmiş silinsin ve metinler yalnızca uygulamadan çıkana kadar tutulsun mu?",
              "Remove any saved archive and keep text only until you quit the app?",
            );
    confirmChange(question, () => invoke("set_history_mode", { mode: next }));
  };

  function edit(entry: Entry) {
    const title = t("Metni düzenle", "Edit text");
    const area = element("textarea");
    area.setAttribute("aria-label", title);
    area.value = entry.text;
    area.maxLength = 65536;
    area.autofocus = true;
    const actions = element("div", "", "hist-bar");
    const submit = (learn: boolean) => {
      const text = area.value.trim();
      const pair = correction(entry.text, text);
      void save(
        () => invoke("edit_history", { id: entry.id, text }),
        () => {
          if (learn && pair) onLearn(pair.from, pair.to);
        },
      );
    };
    const plain = action(
      t("Kaydet", "Save"),
      () => submit(false),
      "hist-primary",
    );
    const learn = action(t("Kaydet ve öğret", "Save and teach"), () =>
      submit(true),
    );
    const preview = element("p", "", "hist-sub");
    function check() {
      const pair = correction(entry.text, area.value);
      learn.hidden = !pair;
      preview.textContent = pair ? pair.from + " → " + pair.to : "";
      plain.disabled = !area.value.trim() || entry.text === area.value.trim();
    }
    area.oninput = check;
    check();
    actions.append(cancel(), learn, plain);
    dialog.replaceChildren(element("strong", title), area, preview, actions);
    dialog.showModal();
  }

  function row(entry: Entry) {
    const { id, text, favorite, created } = entry;
    const item = element("li");
    item.dataset.id = String(id);
    const head = element("div", "", "hist-bar");
    const star = action(
      favorite ? "★" : "☆",
      () => save(() => invoke("favorite_history", { id, favorite: !favorite })),
      "hist-star",
    );
    star.setAttribute("aria-pressed", String(favorite));
    star.title = t("Favori", "Favorite");
    star.setAttribute("aria-label", star.title);
    const copy = action(t("Kopyala", "Copy"), async () => {
      try {
        await invoke("copy_history", { id });
        copy.textContent = t("Kopyalandı", "Copied");
        setTimeout(() => (copy.textContent = t("Kopyala", "Copy")), 1400);
      } catch {
        error();
      }
    });
    head.append(
      star,
      element("time", date.format(created)),
      copy,
      action(t("Düzenle", "Edit"), () => edit(entry)),
      action(
        t("Sil", "Delete"),
        () =>
          confirmChange(t("Bu metin silinsin mi?", "Delete this text?"), () =>
            invoke("delete_history", { id }),
          ),
        "hist-danger",
      ),
    );
    item.append(head, element("p", text, "hist-text"));
    return item;
  }

  function render() {
    if (!state) return;
    const onlyStars = favorites.getAttribute("aria-pressed") === "true";
    const results = state.entries.filter(
      (e) => (!onlyStars || e.favorite) && matchesHistory(e.text, search.value),
    );
    // Rebuilding the rows must not throw keyboard users back to the page start.
    const button = document.activeElement;
    const focused = button?.closest<HTMLElement>("li[data-id]");
    const index = focused
      ? Array.from(focused.querySelectorAll("button")).indexOf(
          button as HTMLButtonElement,
        )
      : -1;
    list.replaceChildren(...results.map(row));
    if (focused && index >= 0)
      (
        list
          .querySelector(`li[data-id="${focused.dataset.id}"]`)
          ?.querySelectorAll("button")[index] ?? search
      ).focus();
    if (!results.length && !state.locked && state.mode !== "off") {
      list.append(
        element(
          "li",
          state.entries.length
            ? t("Eşleşen metin yok.", "No matching text.")
            : t(
                "İlk dikteniz burada görünecek.",
                "Your first dictation will appear here.",
              ),
          "hist-sub",
        ),
      );
    }
  }

  async function reload() {
    const request = ++revision;
    try {
      const next = await invoke<HistoryState>("history_state");
      if (request !== revision || refresh !== reload) return;
      state = next;
      const { entries, locked, unsaved } = state;
      mode.value = state.mode;
      mode.disabled = locked;
      clear.hidden = !locked && !entries.length;
      tools.hidden = stats.hidden = locked || state.mode === "off";
      if (!entries.length) {
        search.value = "";
        favorites.setAttribute("aria-pressed", "false");
      }
      hint.textContent = locked
        ? t(
            "Arşiv açılamadı. Özgün Windows hesabında tekrar deneyin. Tümünü sil seçeneği arşivi kalıcı olarak siler.",
            "Cannot open the archive. Try the original Windows account. Clear all permanently deletes this archive.",
          )
        : state.mode === "off"
          ? t(
              "Metinler geçmişe eklenmez.",
              "Dictations are not added to history.",
            )
          : state.mode === "session"
            ? t(
                "En fazla 100 metin bellekte tutulur. Uygulamadan çıkınca silinir.",
                "Up to 100 texts stay in memory until you quit the app.",
              )
            : t(
                "En fazla 100 metin Windows hesabınızla şifrelenir. Başka bir bilgisayarda açılamayabilir.",
                "Up to 100 texts are encrypted with your Windows account. They may be unavailable on another PC.",
              );
      message.textContent = unsaved
        ? t(
            "Son değişiklikler diske kaydedilemedi.",
            "Recent changes could not be saved to disk.",
          )
        : "";
      const count = entries.length;
      const total = entries.reduce((n, e) => n + words(e.text).length, 0);
      const starred = entries.filter((e) => e.favorite).length;
      stats.textContent = t(
        count + " metin · " + total + " kelime · " + starred + " favori",
        "Dictations " + count + " · Words " + total + " · Favorites " + starred,
      );
      render();
      onLatest(entries[0]?.text ?? "", count, total);
    } catch {
      error();
    }
  }
  refresh = reload;
  await reload();
}
