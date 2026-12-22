# SöyleYaz 0.2.2

- Fixed: text edited in the "Latest text" box was replaced by the next dictation.
- Fixed: multi-line text typed into a chat program (used when the clipboard holds an image, files or
  formatted text) could be sent at the first line break. Line breaks are now typed as Shift+Enter.
- Fixed: the daily update check never ran when the optional "finish setup" step was skipped.
- A downloaded model is selected by itself when the chosen one is not on this PC.
- Text is typed when another program keeps the clipboard busy, instead of failing to paste.
- The new shortcut follows the keyboard layout, so it also works on Turkish F and AZERTY keyboards.
- Writing rules match words such as "IBAN" in Turkish mode, and inserted text may contain tabs.
- The local assistant allows slow computers five minutes, asks Ollama for enough room for long texts and
  reports an error instead of returning a shortened answer.
- Saving the Writing page no longer switches off automatic translation.
- Microphones plugged in while the app is open appear in the list, and a slow audio driver no longer
  freezes the window.
- Changing the interface language keeps the paused state, waits for a running transcription and
  explains why it has to wait. F5 and Ctrl+R no longer discard unsaved work.
- Encrypted history is never written larger than the app can read back.
- Accessibility: keyboard focus stays in place in the history, the recording timer is not read aloud
  every second and the translation box has the right name.
- The build commands in the README work with the default PowerShell settings.

# SöyleYaz 0.2.1

- Fixed: the app did not start with Windows when the optional "finish setup" step was skipped.
  It now registers itself as soon as a speech model is installed, and repairs a missing entry on
  every launch. Turning it off in Task Manager is still respected.
- At login the app now stays in the notification area once it can dictate, instead of opening
  its window because setup was not marked finished.
- A portable copy no longer takes over the installed copy's startup entry.

# SöyleYaz 0.2.0

- Added a dictation workspace, live level meter, a new icon and a midnight theme.
- Added local file transcription and five export formats.
- Added searchable session history, optional Windows encryption and a history-off mode.
- Added per-application writing profiles, approved phrase replacements and Turkish voice punctuation.
- Added optional local editing, summaries and translation through Ollama.

### Fixes from the code review

- Dictation no longer stays stuck in "transcribing" when the speech engine panics or its thread is gone.
- A quick tap is no longer mistaken for a hold when the microphone opens slowly.
- Typed text (when the clipboard holds an image or files) now uses real Enter keys for line breaks.
- A briefly locked clipboard no longer loses the text when it cannot be pasted into an administrator window.
- The update check follows redirects only on api.github.com.
- Settings and history files are read with a size limit.
- SRT exports no longer show HTML entities, and blank lines no longer split subtitle cues.
- The settings page reports unexpected errors in plain words, recovers when the shortcut cannot be
  paused and no longer leaves promise rejections unhandled.

Existing shortcuts, local speech models and portable setup remain supported.
Use the microphone button for a preview or the shortcut to type into another program.
