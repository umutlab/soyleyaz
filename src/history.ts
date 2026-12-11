import { byId } from "./dom";
import { t, type Lang } from "./i18n";
import { api, type HistoryEntry } from "./ipc";

/** Dictated text is only ever set as `textContent`, never as markup. */
export function renderHistory(
  entries: HistoryEntry[],
  lang: Lang,
  onError: (error: unknown) => void,
) {
  const rows = entries.map(({ id, text }) => {
    const row = document.createElement("li");
    const body = document.createElement("span");
    body.textContent = text;
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = t("copy", lang);
    button.addEventListener("click", async () => {
      try {
        await api.copyHistory(id);
        button.textContent = t("copied", lang);
      } catch (error) {
        onError(error);
      }
    });
    row.append(body, button);
    return row;
  });
  byId("history-list").replaceChildren(...rows);
  byId("history-empty").hidden = entries.length > 0;
  byId("history-clear").hidden = entries.length === 0;
}
