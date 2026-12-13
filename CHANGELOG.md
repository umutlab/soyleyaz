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
