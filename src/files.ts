import { invoke } from "@tauri-apps/api/core";
import {
  RATE,
  serialize,
  transcribeFile,
  type Cue,
  type Format,
} from "./file-format";
import "./files.css";

const MAX_BYTES = 256 * 1024 * 1024;

export function initFiles(
  root: HTMLElement,
  en: boolean,
  lockSettings: (busy: boolean) => void,
): void {
  const t = (tr: string, english: string) => (en ? english : tr);
  root.innerHTML = `
    <h2>${t("Ses veya videoyu yazıya dök", "Transcribe audio or video")}</h2>
    <p class="hint">${t(
      "Dosya cihazında işlenir. Ayarlardaki model ve konuşma dili kullanılır.",
      "Your file stays on this device. Transcription uses the model and speech language in Settings.",
    )}</p>
    <div class="file-picker">
      <input type="file" hidden accept="audio/*,video/*,.wav,.mp3,.m4a,.mp4,.webm,.ogg,.flac">
      <button data-choose>${t("Dosya seç", "Choose file")}</button>
      <span data-name>${t("veya buraya bırak · En fazla 256 MiB", "or drop here · Up to 256 MiB")}</span>
    </div>
    <div class="file-actions">
      <button class="primary" disabled data-start>${t("Yazıya dök", "Transcribe")}</button>
      <button data-cancel hidden>${t("İptal", "Cancel")}</button>
      <span role="status" class="hint"></span>
    </div>
    <progress hidden max="1" aria-label="${t("İlerleme", "Progress")}"></progress>
    <div data-result hidden>
      <textarea rows="8" readonly aria-label="${t("Döküm", "Transcript")}"></textarea>
      <div class="file-actions">
        <select aria-label="${t("Dosya biçimi", "Export format")}">
          <option value="txt">TXT</option><option value="srt">SRT</option>
          <option value="vtt">WebVTT</option><option value="json">JSON</option>
          <option value="md">Markdown</option>
        </select>
        <button data-export>${t("Dışa aktar", "Export")}</button>
        <button data-clear>${t("Temizle", "Clear")}</button>
      </div>
    </div>`;
  const input = root.querySelector("input")!;
  const choose = root.querySelector<HTMLButtonElement>("[data-choose]")!;
  const name = root.querySelector<HTMLElement>("[data-name]")!;
  const start = root.querySelector<HTMLButtonElement>("[data-start]")!;
  const cancel = root.querySelector<HTMLButtonElement>("[data-cancel]")!;
  const status = root.querySelector<HTMLElement>("[role=status]")!;
  const progress = root.querySelector("progress")!;
  const result = root.querySelector<HTMLElement>("[data-result]")!;
  const preview = root.querySelector("textarea")!;
  const format = root.querySelector("select")!;
  const save = root.querySelector<HTMLButtonElement>("[data-export]")!;
  const clear = root.querySelector<HTMLButtonElement>("[data-clear]")!;
  const empty = name.textContent;
  const cues: Cue[] = [];
  const refresh = () => {
    preview.value = serialize(cues, format.value as Format);
  };
  format.onchange = refresh;
  choose.onclick = () => input.click();
  function reset() {
    const file = input.files?.[0];
    name.textContent = file?.name ?? empty;
    result.hidden = true;
    progress.hidden = true;
    cues.length = 0;
    preview.value = "";
    status.textContent = "";
    start.disabled = !file || !file.size || file.size > MAX_BYTES;
    if (file && start.disabled) {
      status.textContent = t(
        "Dosya boş veya 256 MiB sınırını aşıyor.",
        "File is empty or exceeds 256 MiB.",
      );
    }
  }
  input.onchange = reset;
  const picker = root.querySelector<HTMLElement>(".file-picker")!;
  // Prevent WebView navigation when the file misses the drop zone.
  for (const event of ["dragover", "drop"])
    window.addEventListener(event, (e) => e.preventDefault());
  picker.ondragover = (e) => {
    e.preventDefault();
    if (!choose.disabled) picker.classList.add("dragging");
  };
  picker.ondragleave = () => picker.classList.remove("dragging");
  picker.ondrop = (e) => {
    e.preventDefault();
    picker.classList.remove("dragging");
    if (choose.disabled || !e.dataTransfer?.files.length) return;
    if (e.dataTransfer.files.length !== 1) {
      status.textContent = t(
        "Her seferinde tek bir dosya bırak.",
        "Drop one file at a time.",
      );
      return;
    }
    input.files = e.dataTransfer.files;
    reset();
  };
  clear.onclick = () => {
    input.value = "";
    reset();
    choose.focus();
  };
  start.onclick = async () => {
    const file = input.files?.[0];
    if (!file || start.disabled) return;
    reset();
    lockSettings(true);
    const job = new AbortController();
    choose.disabled = start.disabled = clear.disabled = true;
    cancel.hidden = cancel.disabled = progress.hidden = false;
    progress.removeAttribute("value");
    status.textContent = t("Ses hazırlanıyor…", "Decoding audio…");
    cancel.onclick = () => {
      job.abort();
      cancel.disabled = true;
      status.textContent = t(
        "Geçerli işlemden sonra duracak…",
        "Stopping after the current step…",
      );
    };
    let decoded = false;
    try {
      const bytes = await file.arrayBuffer();
      job.signal.throwIfAborted();
      const audio = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(
        bytes,
      );
      job.signal.throwIfAborted();
      decoded = true;
      progress.value = 0;
      status.textContent = t("Yazıya dökülüyor…", "Transcribing…");
      await transcribeFile(
        audio,
        job.signal,
        (pcm) =>
          invoke<Cue[]>(
            "file_chunk",
            new Uint8Array(pcm.buffer, 0, pcm.byteLength),
          ),
        (fraction, batch) => {
          progress.value = fraction;
          status.textContent = `${Math.floor(fraction * 100)}%`;
          cues.push(...batch);
          if (batch.length) {
            result.hidden = false;
            refresh();
          }
        },
      );
      status.textContent = cues.length
        ? t("Tamamlandı", "Complete")
        : t("Konuşma bulunamadı.", "No speech detected.");
    } catch (error) {
      status.textContent = job.signal.aborted
        ? t("İptal edildi.", "Cancelled.")
        : !decoded
          ? t(
              "Ses okunamadı. WAV, MP3 veya ses içeren bir MP4 deneyin.",
              "Could not decode audio. Try WAV, MP3 or an MP4 with audio.",
            )
          : error === "model-unavailable"
            ? t(
                "Ayarlardan bir konuşma modeli indirin veya modeli kontrol edin.",
                "Download or check your speech model in Settings.",
              )
            : t(
                "Döküm durdu. Tekrar deneyin.",
                "Transcription stopped. Try again.",
              );
      if (cues.length)
        status.textContent += t(
          " Kısmi döküm hazır.",
          " Partial transcript available.",
        );
    } finally {
      lockSettings(false);
      choose.disabled = start.disabled = clear.disabled = false;
      cancel.hidden = progress.hidden = true;
    }
  };
  save.onclick = () => {
    const link = document.createElement("a");
    const base = input.files?.[0]?.name.replace(/\.[^.]+$/, "") || "transcript";
    link.download = `${base}.${format.value}`;
    const url = URL.createObjectURL(
      new Blob([preview.value], { type: "text/plain;charset=utf-8" }),
    );
    link.href = url;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  };
}
