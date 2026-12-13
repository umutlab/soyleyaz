import { describe, expect, it } from "vitest";
import { RATE, serialize, timestamp, transcribeFile, type Cue } from "./file-format";

const cue = { start_ms: 85, end_ms: 3600456, text: "İş <b> & *ders*" };

describe("transcript exports", () => {
  it("formats subtitle timestamps without wrapping at midnight", () => {
    expect(timestamp(90000001)).toBe("25:00:00.001");
    expect(serialize([cue], "srt")).toBe("1\n00:00:00,085 --> 01:00:00,456\nİş <b> & *ders*\n");
    expect(serialize([cue], "vtt")).toBe("WEBVTT\n\n00:00:00.085 --> 01:00:00.456\nİş &lt;b&gt; &amp; *ders*\n");
  });

  it("keeps a cue together when the text has blank lines", () => {
    const split = { start_ms: 0, end_ms: 1000, text: "bir\n\niki\n" };
    expect(serialize([split], "srt")).toBe("1\n00:00:00,000 --> 00:00:01,000\nbir\niki\n");
    expect(serialize([split], "vtt")).toBe("WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nbir\niki\n");
  });

  it("preserves original text and escapes Markdown", () => {
    expect(serialize([cue], "txt")).toBe(cue.text);
    expect(JSON.parse(serialize([cue], "json"))).toEqual([cue]);
    expect(serialize([cue], "md")).toContain("İş \\<b\\> & \\*ders\\*");
  });
});

const stereo = {
  length: 32 * RATE, numberOfChannels: 2,
  getChannelData: (i: number) => new Float32Array(32 * RATE).fill(i),
};

it("downmixes channels, accounts for every sample and offsets cue timestamps", async () => {
  const output: Cue[] = [];
  let count = 0;
  await transcribeFile(stereo, new AbortController().signal, async pcm => {
    expect(pcm[0]).toBe(.5);
    expect(pcm.length).toBeLessThanOrEqual(30 * RATE);
    count += pcm.length;
    return [{ start_ms: 0, end_ms: pcm.length / 16, text: "ok" }];
  }, (_, cues) => output.push(...cues));
  expect(count).toBe(stereo.length);
  expect(output).toHaveLength(2);
  expect(output[1]?.start_ms).toBe(output[0]?.end_ms);
  expect(output[1]?.end_ms).toBe(32000);
});

it("ignores a response after cancellation and stops issuing requests", async () => {
  const job = new AbortController();
  let calls = 0;
  let updates = 0;
  await expect(transcribeFile(stereo, job.signal, async () => {
    calls++;
    job.abort();
    return [cue];
  }, () => updates++)).rejects.toThrow();
  expect(calls).toBe(1);
  expect(updates).toBe(0);
});
