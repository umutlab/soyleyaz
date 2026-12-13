import { describe, expect, it } from "vitest";
import { matchesHistory, correction } from "./history";

describe("dictation history", () => {
  it("finds Turkish and English case variants, ignoring outer spaces", () => {
    expect(matchesHistory("YENİ IŞIK", " yeni ışık ")).toBe(true);
    expect(matchesHistory("I like it", "i like")).toBe(true);
    expect(matchesHistory("abc", "z")).toBe(false);
  });

  it("extracts just the changed words for explicit learning", () => {
    expect(correction("Yarın an kara yolunda", "Yarın Ankara yolunda"))
      .toEqual({ from: "an kara", to: "Ankara" });
    expect(correction("Yarın", "Yarın sabah")).toBeNull();
    expect(correction("Yarın sabah", "Yarın")).toBeNull();
    expect(correction("same", "same")).toBeNull();
  });
});
