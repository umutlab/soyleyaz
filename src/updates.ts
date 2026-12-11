import { byId } from "./dom";
import { t, type Key, type Lang } from "./i18n";
import type { UpdateStatus } from "./ipc";

/** Release notes come from the network: only ever set as `textContent`. */
export function renderUpdate(status: UpdateStatus, lang: Lang, checked: Key | null) {
  const { configured, release } = status;
  const message = !configured
    ? t("updateUnavailable", lang)
    : release
      ? `${t("update-available", lang)}: ${release.version}`
      : checked
        ? t(checked, lang)
        : "";
  byId("update-status").textContent = message;
  byId("update-found").hidden = !release;
  byId("update-notes").textContent = release?.notes ?? "";
  byId<HTMLButtonElement>("update-check").disabled = !configured || checked === "updateChecking";
}
