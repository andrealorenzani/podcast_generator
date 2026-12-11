# Components, data flow and interfaces

Back to the [architecture overview](architecture.md). Requirement IDs (REQ-NNN) are in [business.md](business.md) and its sub-documents.

## Components

| Component | Responsibility | Requirements |
|---|---|---|
| `main` | Wires the library: starts the server, opens the browser, checks single instance | REQ-001 |
| `web` | Loopback HTTP server (axum), JSON API, embedded page and assets, security checks | REQ-001, REQ-040..043, REQ-052 |
| `store` | Data folder, paths, atomic JSON writes, permissions, IDs | REQ-034, REQ-036, REQ-073 |
| `secrets` | Vast.ai key: keyring, else `0600` file inside the data folder (refused inside a git project); redacting type | REQ-002, REQ-016, REQ-093 |
| `settings` | Limits, credit reminder, dependency and disk checks, pronunciation lists | REQ-003, REQ-004, REQ-011, REQ-071 |
| `text` | Format detection; plain, YAML-layout and XML parsers into turns and diagnostics; overlap and interruption marks (0.3.0); normalisation; sentence split | REQ-042..050, REQ-071, REQ-072, REQ-096, REQ-098 |
| `actors` | Up to 5 actors, name rules, voice model or description, rename plan | REQ-051, REQ-060..063 |
| `audio` | WAV read and write, MP3 decode (0.3.0), resampling, clip checks, cut at pauses (0.3.0), loudness, timeline with overlaps and interruptions (0.3.0), joining with pauses, MP3 export, disclosure note | REQ-022, REQ-024, REQ-026, REQ-074..076, REQ-079, REQ-096, REQ-097, REQ-099, REQ-100 |
| `imports` (0.3.0) | Uploaded recordings: stored under UUIDs, decoded, cut, matched to sentences by transcript, missing-material list | REQ-099..101 |
| `recording` | Capture from the chosen audio card and channel (`cpal`), level meter, takes streamed to disk and repaired after a crash, emotion script packs, minutes per style | REQ-020..024, REQ-085..087 |
| `voices` | Saved voice folder, pinned versions, checksums, export and import, consent record, recordings kept | REQ-034..036, REQ-038, REQ-039 |
| `python_env` | Installs `uv` (pinned), the locked laptop environment, disk check, speed check | REQ-004, REQ-005 |
| `engine` | Trait `TtsEngine`; `ProcessEngine` talks to the laptop worker over JSON lines (0.3.0: also `transcribe`); a fake engine for tests | REQ-064, REQ-065, REQ-073, REQ-100 |
| `generation` | Local episode job: sentence clips, manifest, flags and retry with another seed, one actor at a time, assembly | REQ-072..078 |
| `cost` | Quotes, limits (price, run time, spending), ledger of estimated and billed amounts, training and render estimates (presets, hours, total) | REQ-010, REQ-011, REQ-016, REQ-090, REQ-094 |
| `vast` | Vast.ai REST client (offers with their fields, create, list with labels, destroy, confirm gone, charges); base URL configurable | REQ-010, REQ-012..014, REQ-091, REQ-094 |
| `ssh` | Runs `ssh`/`scp` with argument lists (no shell), per-job known-hosts file, one-off key files, resumable download by byte offset | REQ-027, REQ-028, REQ-081, REQ-089 |
| `training` | Training job: readiness check, questions and quote, offer, upload with checksums, remote run, resumable download, checksums, destroy, trial run | REQ-026..033, REQ-037, REQ-088..090, REQ-092 |
| `rental` | Life of a rented machine shared by training and cloud render: create, run, download window (0.3.0), destroy, confirm; leftover list, idle flag, catch-up at start-up | REQ-012..014, REQ-092 |
| `cloud_render` | Cloud episode job: uploads voices and text, renders missing lines, downloads, destroys; offer chosen by the owner | REQ-080..084, REQ-095 |
| `jobs` | In-process job runner, one job per kind at a time, persisted state, progress for the page, catch-up of running jobs; kind `import` (0.3.0) | REQ-031, REQ-073, REQ-077, REQ-078, REQ-092 |
| `system` | Sleep inhibit (D-Bus on Linux from 0.3.0; `caffeinate` on macOS and a PowerShell helper on Windows, no `keepawake`), desktop notification, free disk space, memory reading | REQ-004, REQ-005, REQ-077 |

Python side (files embedded in the binary with `rust-embed`, written into the data folder at install):

| Part | Runs on | Content |
|---|---|---|
| Laptop worker | Laptop, CPU | Loads one model, renders one actor's sentences from JSON-line requests, writes WAV clips; designs the reference voice of a described actor |
| Training scripts | Rented GPU | Data preparation and fine-tuning from the upstream Qwen3-TTS finetuning scripts (vendored, Apache-2.0, notice kept), checkpoint per epoch, held-out test renders, transcript check with `faster-whisper` (MIT) |
| Render script | Rented GPU | Renders the listed lines with the uploaded voices, writes clips and a status file |

## Data flow

**Voice training (once per voice)**

1. `recording` captures 48 kHz mono WAV takes; each take is checked (`audio`) and streamed to `recordings/` while it is recorded, so a crash loses at most the take in progress.
2. `training` checks the readiness per style and language (REQ-088) and builds the clip list (3-15 s, 5% held out); problems are listed before any rental.
3. The owner answers the training questions (preset, GPU, disk, price, run time, checkpoints, languages, trial run (optional), download window (0.3.0, preset 3 hours, 1 to 24 hours); batch size and learning rate as advanced questions). `vast` offers are shown with their fields; `cost` makes a quote (offer, choices, price per hour, estimated total, quote ID valid 10 minutes). Nothing is rented without the owner's click on that quote.
4. `vast` creates the instance from a pinned image with the one-off public key in the start script and the cost timer. The instance key is kept only in the job file (mode `0600`), never logged, and never sent to the rented machine except as the instance's own key.
5. `ssh` uploads the clips and the transcripts; the remote Whisper check reports misreads.
6. Remote scripts prepare the data, train, write one checkpoint per epoch and render the test sentences.
7. `ssh` downloads the chosen checkpoints by byte offset, resuming after a cut (three attempts per file); `audio`/`voices` verify SHA-256 and write the voice folder with pinned versions.
8. When every file of the result is downloaded and passes its SHA-256 check, `vast` destroys the instance and lists instances until it is gone (REQ-012). A failure at any step still goes to destroy, except a finished result not yet downloaded: that machine is kept until the download window ends, then its own timer destroys it (0.3.0, see [download window](architecture-cloud-storage.md)).
9. Catch-up: if the app was closed, the next start matches the instances with the job labels and resumes the flow at step 6 or 7 (see Start-up).

**Episode, local (default)**

1. `text` parses the editor text on every change; diagnostics are returned to the page (underlined lines).
2. `generation` normalises and splits the text, writes `clips.json` (one entry per sentence: actor, text hash, seed, state).
3. For each actor in turn, `engine` starts the laptop worker with that actor's model, renders its pending sentences, saves each WAV at once and updates the manifest.
4. `audio` checks each clip; suspicious ones are rendered again with another seed.
5. Clips are joined in script order with pauses, normalised to about -16 LUFS, exported as WAV or MP3 with the disclosure note. 0.3.0: `audio` places each turn on a timeline; an overlap starts at the middle of the previous turn and both play, an interruption cuts the previous voice with a 20 ms fade; the mix is never clipped.
6. An interrupted job resumes from the manifest: only pending clips are rendered.

**Imported recordings (0.3.0, once per file)**

1. The page uploads the file (multipart, streamed); `imports` stores it under a UUID after the magic-byte check.
2. `audio` decodes it (WAV with `hound`, MP3 with `symphonia`) and writes the 48 kHz master; files over 15 s are cut at the longest pauses into 3-15 s clips, or listed as not cuttable.
3. `engine` transcribes each clip on the laptop (`transcribe`, `base` model, CPU); `imports` matches the text to a sentence of the same style and language; no match or a tie lists the clip for manual assignment.
4. Accepted clips count toward the minimums; the readiness check (REQ-088) and the missing-material list (REQ-101) read the same index. Non-owner voices need the consent record first (REQ-038). The job runs alone (kind `import`).

**Episode, cloud (per episode, after a click)**: same as local, but `cloud_render` uploads the voice folders and the pending lines, the remote script writes clips, and they are downloaded and assembled locally. Only missing lines are rendered (REQ-082). The episode warns when local and cloud clips are mixed (REQ-083). The owner picks the offer from the list shown with its estimate (REQ-095); the voice keeps its pinned model size.

## Interfaces

- **Web page to server**: HTTP+JSON on `127.0.0.1:<port>` under `/api/`, with `Host`, `Origin` and session-token checks (see [security](architecture-security.md)). Main resources: settings, actors, episodes (text and format), recordings, voices (export and import), quotes, jobs (list, progress, cancel), instances (list, destroy; replaces the former leftover route). Progress is polled once per second.
- **Server to laptop worker**: one JSON object per line on stdin and stdout; messages `load`, `render`, `design`, `ping`; responses with progress and file paths. The worker never reads the network except the one-time model download.
- **Server to Vast.ai**: REST over HTTPS, `Authorization: Bearer` header, endpoints in the [dependency notes](architecture-dependencies.md). Offers, instance list with labels, charges (billed cost). No CLI is used.
- **Page to server, 0.2.0**: offers for a set of options; training quote and start (start takes only the quote ID); render quote and start; catch-up list with the actions "download", "destroy", "keep". Times are Unix milliseconds; the page formats them.
- **Server to rented machine**: `ssh`/`scp` with a one-off key; the remote scripts write `status.json` that the server polls.
- **Import and export**: one tar file per voice (uncompressed), validated on import (no absolute paths, no `..`, regular files only, size cap).
- **Page to server, 0.3.0**: `POST /api/voices/{id}/imports/{lang}` (multipart, one audio file per request, 512 MiB cap on this route); import job state and progress through the jobs routes; `GET /api/voices/{id}/missing` (text file with the sentences and minutes still needed); the status line shows the number of overlaps and interruptions.

## Storage layout

```
~/.local/share/voice-podcast/          (mode 0700)
  config.json                          settings, limits, actors, pronunciation lists
  ledger.json                          amounts spent per job
  vast.key                             only if no keyring service exists (mode 0600)
  python/                              uv binary, laptop environment, embedded worker scripts
  recordings/<voice-id>/<lang>/  48 kHz WAV takes (streamed, header repaired after a crash), manifest.json
  recordings/<voice-id>/<lang>/imports/  imported files as <uuid>.wav or .mp3 (0.3.0), their 48 kHz masters and cut clips
  voices/<voice-id>/                   checkpoint/, reference.wav, voice.json (settings, versions, consent, checksums)
  episodes/<episode-id>/               episode.json, text file, clips/, out/ (WAV, MP3, notes)
  jobs/<job-id>.json                   job state
  logs/                                no text of episodes, no keys
```

Identifiers are UUIDs. Paths are never built from user text (voice and actor names are only compared, never used as paths).

## Job model

- Kinds: `generation` (local), `cloud_render`, `training`, `import` (0.3.0). One running job per kind; generation, import and training never run at the same time on the laptop (CPU and memory).
- States: `queued`, `running`, `done`, `failed`, `cancelled`, `interrupted`. A job left `running` at start-up becomes `interrupted` and is offered for resume.
- Each job file is written atomically (temporary file, `fsync`, rename) at every state change and at each clip.
- Closing a popup never changes a job; the sidebar shows the job state.
- 0.2.0 catch-up: a training or cloud job file holds the instance ID, the label (job UUID), the remote status last read and the amounts (estimate, billed). A `running` training continues on the rented machine, which runs its own timer; the app only reconnects.

## Start-up

1. Single-instance check (lock file with PID; a stale lock is taken over).
2. Load config; mark interrupted jobs; list rented instances (REQ-014, REQ-092) and match them to job labels. Outcomes: a training or cloud render still running is reconnected and its progress shown; a finished one is offered for download while its window is open (an expired one is listed as lost, with its cost); an instance with no running job is flagged as idle and kept until the owner chooses destroy (never destroyed silently). Each instance shows its state and cost so far.
3. Bind `127.0.0.1` on a free port, create the session token, open the browser.
