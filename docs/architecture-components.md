# Components, data flow and interfaces

Back to the [architecture overview](architecture.md). Requirement IDs (REQ-NNN) are in [business.md](business.md) and its sub-documents. The module list of the built code is in `docs/code-architecture.md` (written by the principal engineer).

## Components

| Component | Responsibility | Requirements |
|---|---|---|
| `main` | Wires the library: single-instance check, Linux launcher entry, starts the window | REQ-001 |
| `ui` (0.4.0) | Native window (egui/eframe): navigation, screens, popups, dialogue editor, file dialog, texts; calls `app` only. See [user interface](architecture-ui.md) | REQ-001, REQ-040..053, REQ-107 |
| `app` (0.4.0) | Typed service functions for every screen (former web handlers without HTTP); starts jobs; view models | REQ-107 |
| `store` | Data folder, paths, atomic JSON writes, permissions, IDs | REQ-034, REQ-036, REQ-073 |
| `secrets` | Four provider keys (Vast.ai, GPU.ai, Packet.ai, RunPod): keyring, else `0600` file inside the data folder (refused inside a git project); redacting type | REQ-002, REQ-016, REQ-093, REQ-114 |
| `settings` | Limits, credit reminder, dependency and disk checks, pronunciation lists | REQ-003, REQ-004, REQ-011, REQ-071 |
| `text` | Format detection; plain, YAML-layout and XML parsers into turns and diagnostics; overlap and interruption marks (0.3.0); normalisation; sentence split; 0.5.0: `render` to any format and `reformat` (refuses on errors) | REQ-042..050, REQ-071, REQ-072, REQ-096, REQ-098, REQ-133, REQ-134 |
| `actors` | Up to 5 actors, name rules, voice model or description, rename plan | REQ-051, REQ-060..063 |
| `audio` | WAV read and write, MP3 decode, resampling, clip checks, cut at pauses, loudness, timeline with overlaps and interruptions, joining with pauses, MP3 export, disclosure note; 0.5.0: level histogram of a take | REQ-022, REQ-024, REQ-026, REQ-074..076, REQ-079, REQ-096, REQ-097, REQ-099, REQ-100, REQ-126 |
| `imports` | Chosen recordings copied under UUIDs (magic-byte check, 512 MiB cap, streamed), decoded, cut, matched to sentences by transcript, missing-material list | REQ-099..101 |
| `recording` | Capture from the chosen audio card and channel (`cpal`), level meter, takes streamed to disk and repaired after a crash, emotion script packs, minutes per style; `script_doc`: the markdown script (0.4.0). 0.5.0: `folder` (training-data folders found by voice identifier, rename, one-time move), `progress` (completion bars, style colours, next sentence), microphone rule in `device` | REQ-020..024, REQ-085..087, REQ-117..127 |
| `voices` | Saved voice folder, pinned versions, checksums, export and import, consent record, recordings kept | REQ-034..036, REQ-038, REQ-039 |
| `python_env` | Installs `uv` (pinned), the locked laptop environment, disk check, speed check | REQ-004, REQ-005 |
| `engine` | Trait `TtsEngine`; `ProcessEngine` talks to the laptop worker over JSON lines (also `transcribe`); a fake engine for tests | REQ-064, REQ-065, REQ-073, REQ-100 |
| `generation` | Local episode job: sentence clips, manifest, flags and retry with another seed, one actor at a time, assembly | REQ-072..078 |
| `cost` | Quotes, limits (price, run time, spending), ledger of estimated and billed amounts, training and render estimates; price units per provider; 0.5.0: `forecast` (time as a range with its parts, speed per GPU model) for Check costs | REQ-010, REQ-011, REQ-016, REQ-090, REQ-094, REQ-106, REQ-110, REQ-131 |
| `providers` (0.4.0) | Trait `GpuProvider`, capability table (destroy timer, cost reading), offers of all keyed providers | REQ-108..112 |
| `providers/vast` | Vast.ai REST client (offers, create, list with labels, destroy, confirm gone, charges); base URL configurable | REQ-010, REQ-012..014, REQ-091, REQ-094 |
| `providers/runpod` (0.4.0) | RunPod REST client: catalog offers, pod create with terminate-on-exit, billing, destroy, confirm gone | REQ-109..111, REQ-114 |
| `providers/gpuai` (0.4.0) | GPU.ai REST client: pricing offers, instance create with one deadline and the cap, account key for the rental (removed after), usage, destroy, confirm gone | REQ-010, REQ-011, REQ-013, REQ-109..111, REQ-114 |
| `providers/packetai` (0.4.0) | Packet.ai REST client: launch options, instance create, connection, destroy, confirm gone; no deadline and no cost reading | REQ-109, REQ-111..114 |
| `audio::clean` (0.6.0, planned) | Take cleaning with filters only: high-pass, spectral gate (`realfft`), silence trim, gain to -2 dBFS; three streaming passes; report per take | REQ-135..137 ([cleaning](architecture-cleaning.md)) |
| `app::offers` (0.6.0, planned) | Background offer search per keyed provider: slots, generation, one search at a time, spacing and 429 handling; read-only | REQ-138..140 ([offers](architecture-offers.md)) |
| `ssh` | Runs `ssh`/`scp` with argument lists (no shell), per-job known-hosts file, one-off key files, resumable download by byte offset | REQ-027, REQ-028, REQ-081, REQ-089, REQ-105 |
| `training` | Training job: readiness check, questions and quote, offer, upload with checksums, remote run, resumable download, checksums, destroy, trial run | REQ-026..033, REQ-037, REQ-088..090, REQ-092 |
| `rental` | Life of a rented machine shared by training and cloud render, for every provider: create, run, download window, destroy, confirm; leftover list, idle flag, catch-up at start-up | REQ-012..014, REQ-092, REQ-102..106, REQ-111..113 |
| `cloud_render` | Cloud episode job: uploads voices and text, renders missing lines, downloads, destroys; offer chosen by the owner | REQ-080..084, REQ-095 |
| `jobs` | In-process job runner, one job per kind at a time, persisted state with the provider name, progress for the window, catch-up of running jobs | REQ-031, REQ-073, REQ-077, REQ-078, REQ-092, REQ-113 |
| `system` | Sleep inhibit (D-Bus on Linux; `caffeinate` on macOS and a PowerShell helper on Windows), Linux launcher entry, desktop notification, free disk space, memory reading | REQ-001, REQ-004, REQ-005, REQ-077 |

Python side (files embedded in the binary with `rust-embed`, written into the data folder at install):

| Part | Runs on | Content |
|---|---|---|
| Laptop worker | Laptop, CPU | Loads one model, renders one actor's sentences from JSON-line requests, writes WAV clips; designs the reference voice of a described actor; transcribes imports |
| Training scripts | Rented GPU | Data preparation and fine-tuning from the upstream Qwen3-TTS finetuning scripts (vendored, Apache-2.0, notice kept), checkpoint per epoch, held-out test renders, transcript check with `faster-whisper` (MIT) |
| Render script | Rented GPU | Renders the listed lines with the uploaded voices, writes clips and a status file |
| Start script (template) | Rented machine | Deadline arguments: run-time limit and download window; runs the job under `timeout`, writes `status.json`, ends the container at the deadline (RunPod), is ended by the server deadline (GPU.ai), destroys with its instance key (Vast.ai), or is ended by the laptop alone (Packet.ai) |

## Data flow

**Voice training (once per voice)**

1. `recording` captures 48 kHz mono WAV takes; each take is checked (`audio`) and streamed to the voice's folder under `training-data/` while it is recorded (0.5.0; `recordings/` in 0.4.0), so a crash loses at most the take in progress.
2. `training` checks the readiness per style and language (REQ-088) and builds the clip list (3-15 s, 5% held out); problems are listed before any rental.
3. The owner answers the training questions (preset, provider, GPU, disk, price, run time, download window, checkpoints, languages, trial run (optional); batch size and learning rate as advanced questions). `providers` lists the offers of every keyed provider; `cost` makes a quote (offer, choices, price per hour, estimated total and window, quote ID valid 10 minutes). Nothing is rented without the owner's click on that quote.
4. `providers` creates the instance from a pinned image with the access of its provider (one-off key; Packet.ai: the owner's standing key) and the deadlines (see the start script). The instance key or the provider's own mechanism is kept only in the job file (mode `0600`), never logged, never sent to the rented machine except as the instance's own key.
5. `ssh` uploads the clips and the transcripts; the remote Whisper check reports misreads.
6. Remote scripts prepare the data, train, write one checkpoint per epoch and render the test sentences.
7. `ssh` downloads the chosen checkpoints by byte offset, resuming after a cut (three attempts per file); `audio`/`voices` verify SHA-256 and write the voice folder with pinned versions.
8. When every file is downloaded and passes its SHA-256 check, `providers` destroys the instance and confirms it is gone (REQ-012, REQ-111). A failure at any step still goes to destroy, except a finished result not yet downloaded: that machine waits for the download window, then its timer destroys it (see [download window](architecture-cloud-storage.md)).
9. Catch-up: if the app was closed, the next start matches the instances of each provider with the job labels and resumes the flow at step 6 or 7 (see Start-up).

**Episode, local (default)**

1. `text` parses the editor text on every change; diagnostics are shown as coloured and underlined lines in the editor.
2. `generation` normalises and splits the text, writes `clips.json` (one entry per sentence: actor, text hash, seed, state).
3. For each actor in turn, `engine` starts the laptop worker with that actor's model, renders its pending sentences, saves each WAV at once and updates the manifest.
4. `audio` checks each clip; suspicious ones are rendered again with another seed.
5. Clips are joined in script order with pauses, normalised to about -16 LUFS, exported as WAV or MP3 with the disclosure note. `audio` places each turn on a timeline; an overlap starts at the middle of the previous turn and both play, an interruption cuts the previous voice with a 20 ms fade; the mix is never clipped.
6. An interrupted job resumes from the manifest: only pending clips are rendered.

**Imported recordings (once per file)**

1. The owner picks the file in the file dialog; `imports` copies it under a UUID after the magic-byte check (512 MiB per file, streamed).
2. `audio` decodes it (WAV with `hound`, MP3 with `symphonia`) and writes the 48 kHz master; files over 15 s are cut at the longest pauses into 3-15 s clips, or listed as not cuttable.
3. `engine` transcribes each clip on the laptop (`transcribe`, `base` model, CPU); `imports` matches the text to a sentence of the same style and language; no match or a tie lists the clip for manual assignment.
4. Accepted clips count toward the minimums; the readiness check (REQ-088) and the missing-material list (REQ-101) read the same index. Non-owner voices need the consent record first (REQ-038). The job runs alone (kind `import`).

**Script document (0.4.0)**

1. Creating a voice writes `voices/<id>/script.md` (headings per style, sentences as items).
2. The owner edits or records from it in another application; "Reload" (or opening the recording step) reads it back through `script_doc`; errors are listed; the recording step and the training labels use the result. 0.5.0 (planned): the document is not shown in the recording step; it is downloaded from Record externally; the read-back is kept for labels and import matching (owner's answer Q3).

**Episode, cloud (per episode, after a click)**: same as local, but `cloud_render` uploads the voice folders and the pending lines, the remote script writes clips, and they are downloaded and assembled locally. Only missing lines are rendered (REQ-082). The episode warns when local and cloud clips are mixed (REQ-083). The owner picks the offer from the list shown with its estimate (REQ-095); the voice keeps its pinned model size.

## Interfaces

- **Window to services (0.4.0)**: Rust function calls from `ui` to `app`; no HTTP, no port, no session token. Every function the former web API had is one service call (the list is in the code index). Quotes are called with their ID only; times are Unix milliseconds, formatted by the window.
- **Job state to window**: each job writes its state under its lock; the window reads a snapshot in each frame; jobs request a repaint when the state changes.
- **Server to laptop worker**: one JSON object per line on stdin and stdout; messages `load`, `render`, `design`, `transcribe`, `ping`; responses with progress and file paths. The worker never reads the network except the one-time model download.
- **Server to providers**: REST over HTTPS, one module per provider; Vast.ai uses `Authorization: Bearer` and no CLI; RunPod `https://api.runpod.io/v2` with Bearer; GPU.ai (one-off key registered on the owner's account per rental) and Packet.ai (standing account key; no key field in its API) in 0.4.0 (see [providers](architecture-providers.md)).
- **Server to rented machine**: `ssh`/`scp` with a one-off key; the remote scripts write `status.json` that the app reads.
- **Import and export**: one tar file per voice (uncompressed), validated on import (no absolute paths, no `..`, regular files only, size cap).
- **Operating system**: keyring (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows), D-Bus sleep inhibit on Linux, `caffeinate` and a PowerShell helper on macOS and Windows, the desktop launcher entry on Linux (the macOS bundle and the Windows shortcut are built by CI), `open` for the script document and the export folder, `ssh` and `scp` from `PATH`.

## Storage layout

```
~/.local/share/voice-podcast/          (mode 0700; the data folder is unchanged in 0.4.0)
  config.json                          settings, limits, actors, pronunciation lists
  ledger.json                          amounts reserved and billed per job and provider
  vast.key, gpuai.key, packetai.key, runpod.key   only if no keyring service exists (mode 0600), one per provider
  python/                              uv binary, laptop environment, embedded worker scripts
  training-data/<voice name>/          (0.5.0; replaces recordings/<voice-id>/ after a one-time move) set.json (voice identifier, name)
  training-data/<voice name>/<lang>/   48 kHz WAV takes (streamed, header repaired after a crash), takes.json
  training-data/<voice name>/<lang>/imports/  imported files as <uuid>.wav or .mp3, their 48 kHz masters and cut clips
  voices/<voice-id>/                   checkpoint/, reference.wav, references/<lang>/<style>.wav and references.json (0.6.1), voice.json (settings, versions, consent, checksums, files), how-to-load.txt (0.6.1), script.md
  episodes/<episode-id>/               episode.json, text file, clips/, out/ (WAV, MP3, notes)
  jobs/<job-id>.json                   job state (kind, provider, instance ID, label, deadlines, amounts)
  logs/                                no text of episodes, no keys
```

Identifiers are UUIDs. Paths are never built from user text, with one exception from 0.5.0: a training-data folder is named by its voice name, which must pass the name rules of REQ-051 first (ADR-068). Actor names are only compared, never used as paths.

## Job model

- Kinds: `generation` (local), `cloud_render`, `training`, `import`. One running job per kind; generation, import and training never run at the same time on the laptop (CPU and memory).
- States: `queued`, `running`, `done`, `failed`, `cancelled`, `interrupted`. A job left `running` at start-up becomes `interrupted` and is offered for resume.
- Each job file is written atomically (temporary file, `fsync`, rename) at every state change and at each clip.
- Closing a popup never changes a job; the window shows the job state.
- Rental jobs (training, cloud render) keep the provider, the instance ID, the label (job UUID), the deadlines, the remote status last read and the amounts (estimate, billed). A `running` job continues on the rented machine, which runs its own deadlines; the app only reconnects.

## Start-up

1. Single-instance check (lock file with PID; a stale lock is taken over).
2. Load config; mark interrupted jobs; for each provider with a key, list the rented instances (REQ-014, REQ-092, REQ-113) and match them to job labels. Outcomes: a training or cloud render still running is reconnected and its progress shown; a finished one is offered for download while its window is open (an expired one is listed as lost, with its cost); an instance with no running job is flagged as idle and kept until the owner chooses destroy (never destroyed silently). Each instance shows its provider, state and cost so far.
3. Linux: write the launcher entry if missing or changed (REQ-001).
4. Open the window. No port, no browser.
