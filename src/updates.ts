import { byId } from "./dom";
import { t, type Lang } from "./i18n";
import type { UpdateStatus } from "./ipc";
import { updateMessage, type CheckState } from "./logic";

/** Release notes come from the network: only ever set as `textContent`. */
export function renderUpdate(status: UpdateStatus, lang: Lang, checked: CheckState) {
  const { configured, release } = status;
  const key = updateMessage(configured, release !== null, checked);
  const suffix = key === "update-available" ? `: ${release?.version}` : "";
  byId("update-status").textContent = key ? `${t(key, lang)}${suffix}` : "";
  byId("update-found").hidden = !release;
  byId("update-notes").textContent = release?.notes ?? "";
  byId<HTMLButtonElement>("update-check").disabled = !configured || checked === "updateChecking";
}
