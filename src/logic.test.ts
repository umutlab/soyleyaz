import { describe, expect, test } from "vitest";
import { dictionaries, t } from "./i18n";
import {
  canFinishSetup,
  formatTime,
  overlayView,
  shortcutFrom,
  shouldSelect,
  serial,
  updateMessage,
} from "./logic";

const keys = (over: Partial<KeyboardEvent>) =>
  ({ ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, code: "", ...over });

describe("i18n", () => {
  test("turkish and english have identical keys and no empty text", () => {
    expect(Object.keys(dictionaries.en).sort()).toEqual(Object.keys(dictionaries.tr).sort());
    for (const lang of ["tr", "en"] as const)
      for (const value of Object.values(dictionaries[lang])) expect(value).not.toBe("");
  });
});

describe("shortcutFrom", () => {
  test("formats ctrl shift space", () => {
    expect(shortcutFrom(keys({ ctrlKey: true, shiftKey: true, code: "Space" }))).toBe(
      "Ctrl+Shift+Space",
    );
  });
  test("formats letters, digits, function and windows keys", () => {
    expect(shortcutFrom(keys({ altKey: true, code: "KeyD" }))).toBe("Alt+D");
    expect(shortcutFrom(keys({ metaKey: true, code: "Digit1" }))).toBe("Super+1");
    expect(shortcutFrom(keys({ code: "F9" }))).toBe("F9");
  });
  test("follows the keyboard layout instead of the key position", () => {
    const pressed = (keyCode: number) =>
      shortcutFrom({ ...keys({ ctrlKey: true, altKey: true, code: "KeyQ" }), keyCode });
    expect(pressed(70)).toBe("Ctrl+Alt+F");
    expect(pressed(229)).toBe("Ctrl+Alt+Q");
    expect(pressed(221)).toBeNull();
  });
  test("rejects a combination without a normal key", () => {
    expect(shortcutFrom(keys({ ctrlKey: true, code: "ControlLeft" }))).toBeNull();
  });
  test("rejects keys that would hijack typing", () => {
    expect(shortcutFrom(keys({ code: "KeyA" }))).toBeNull();
    expect(shortcutFrom(keys({ shiftKey: true, code: "KeyA" }))).toBeNull();
  });
});

describe("shortcutFrom paste keys", () => {
  test("rejects keys the app or editors depend on", () => {
    for (const code of ["KeyA", "KeyC", "KeyV", "KeyX", "KeyZ"])
      expect(shortcutFrom(keys({ ctrlKey: true, code }))).toBeNull();
    expect(shortcutFrom(keys({ ctrlKey: true, shiftKey: true, code: "KeyV" }))).toBe(
      "Ctrl+Shift+V",
    );
  });
});

describe("updateMessage", () => {
  test("a running or failed check is never hidden by an older result", () => {
    expect(updateMessage(true, true, "updateChecking")).toBe("updateChecking");
    expect(updateMessage(true, true, "updateFailed")).toBe("updateFailed");
    expect(updateMessage(true, true, null)).toBe("update-available");
    expect(updateMessage(true, false, "updateLatest")).toBe("updateLatest");
    expect(updateMessage(true, false, null)).toBeNull();
    expect(updateMessage(false, false, null)).toBe("updateUnavailable");
  });
});

describe("serial", () => {
  test("a later task waits for the earlier one, even if it fails", async () => {
    const run = serial();
    const order: string[] = [];
    const first = run(async () => {
      await new Promise((done) => setTimeout(done, 10));
      order.push("first");
      throw new Error("x");
    });
    const second = run(async () => void order.push("second"));
    await expect(first).rejects.toThrow("x");
    await second;
    expect(order).toEqual(["first", "second"]);
  });
});

describe("formatTime", () => {
  test("formats 4 seconds as 0:04", () => {
    expect(formatTime(4)).toBe("0:04");
    expect(formatTime(65.9)).toBe("1:05");
  });
});

describe("overlayView", () => {
  test("renders listening with a timer", () => {
    expect(overlayView("listening", null, 4, "tr")).toEqual({
      mode: "listening",
      label: t("listening", "tr"),
      time: "0:04",
    });
  });
  test("renders transcribing without a timer", () => {
    expect(overlayView("transcribing", null, 4, "en")).toEqual({
      mode: "transcribing",
      label: t("transcribing", "en"),
      time: "",
    });
  });
  test("a notice takes precedence", () => {
    expect(overlayView("transcribing", "copied-only", 0, "en").label).toBe(
      t("copied-only", "en"),
    );
  });
});

describe("canFinishSetup", () => {
  test("needs the selected model on disk", () => {
    const status = [{ id: "small", bytes: 1, downloaded: true }] as const;
    expect(canFinishSetup([...status], "large-v3-turbo")).toBe(false);
    expect(canFinishSetup([...status], "small")).toBe(true);
  });
});

test("a downloaded model replaces a selected one that is missing", () => {
  const status = (large: boolean) => [
    { id: "large-v3-turbo" as const, bytes: 1, downloaded: large },
    { id: "small" as const, bytes: 1, downloaded: true },
  ];
  expect(shouldSelect(status(false), "large-v3-turbo", "small")).toBe(true);
  expect(shouldSelect(status(true), "large-v3-turbo", "small")).toBe(false);
  expect(shouldSelect(status(false), "small", "large-v3-turbo")).toBe(false);
});
