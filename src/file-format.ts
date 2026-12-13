export interface Cue {
  start_ms: number;
  end_ms: number;
  text: string;
}

export type Format = "txt" | "srt" | "vtt" | "json" | "md";

export function timestamp(ms: number, separator = "."): string {
  const two = (n: number) => String(Math.floor(n)).padStart(2, "0");
  return (
    [two(ms / 3600000), two((ms / 60000) % 60), two((ms / 1000) % 60)].join(
      ":",
    ) +
    separator +
    String(ms % 1000).padStart(3, "0")
  );
}

export function serialize(cues: Cue[], format: Format): string {
  if (format === "json") return JSON.stringify(cues, null, 2);
  if (format === "txt") return cues.map((cue) => cue.text).join("\n");
  if (format === "md")
    return cues
      .map((cue) => {
        const text = cue.text.replace(/[\\`*_{}[\]()<>#+.!|~-]/g, "\\$&");
        return `**${timestamp(cue.start_ms)}** ${text}`;
      })
      .join("\n\n");
  const srt = format === "srt";
  const time = (ms: number) => timestamp(ms, srt ? "," : ".");
  return (
    (srt ? "" : "WEBVTT\n\n") +
    cues
      .map((cue, i) => {
        // A blank line ends a cue in both formats.
        const plain = cue.text.trim().replace(/\n\s*\n/g, "\n");
        // Only WebVTT decodes entities; SRT players would show them literally.
        const text = srt
          ? plain
          : plain
              .replaceAll("&", "&amp;")
              .replaceAll("<", "&lt;")
              .replaceAll(">", "&gt;");
        return (
          (srt ? `${i + 1}\n` : "") +
          `${time(cue.start_ms)} --> ${time(cue.end_ms)}\n${text}\n`
        );
      })
      .join("\n")
  );
}

export const RATE = 16000;

// Prefer a quiet 100 ms boundary near the end of each 30-second window.
function boundary(pcm: Float32Array): number {
  const step = RATE / 10;
  let best = Infinity;
  let end = pcm.length;
  // Leave at least one second for the final chunk, even just over 30 s.
  for (let i = pcm.length - RATE - step; i >= 25 * RATE; i -= step) {
    let energy = 0;
    for (let j = i; j < i + step; j++) energy += pcm[j]! ** 2;
    if (energy < best) {
      best = energy;
      end = i + step / 2;
    }
  }
  return end;
}

export async function transcribeFile(
  audio: Pick<AudioBuffer, "length" | "numberOfChannels" | "getChannelData">,
  signal: AbortSignal,
  recognize: (pcm: Float32Array) => Promise<Cue[]>,
  update: (progress: number, cues: Cue[]) => void,
) {
  const channels = Array.from({ length: audio.numberOfChannels }, (_, i) =>
    audio.getChannelData(i),
  );
  let offset = 0;
  while (offset < audio.length) {
    signal.throwIfAborted();
    const mono = new Float32Array(Math.min(audio.length - offset, RATE * 30));
    for (const channel of channels) {
      for (let i = 0; i < mono.length; i++) {
        mono[i] = mono[i]! + channel[offset + i]! / channels.length;
      }
    }
    const length =
      offset + mono.length < audio.length ? boundary(mono) : mono.length;
    const cues = await recognize(mono.subarray(0, length));
    signal.throwIfAborted();
    const ms = Math.round((offset * 1000) / RATE);
    offset += length;
    update(
      offset / audio.length,
      cues.map((cue) => ({
        start_ms: ms + cue.start_ms,
        end_ms: ms + cue.end_ms,
        text: cue.text,
      })),
    );
  }
}
