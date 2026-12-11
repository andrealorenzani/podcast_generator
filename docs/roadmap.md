# Roadmap

Improvements and known limits for future versions, grouped by area. Each item names the version it came from.

## Features

- **Chatterbox Multilingual fallback** — a second local speech model, used only if Qwen3-TTS does not satisfy the owner; its licence (MIT) and Italian quality must be checked first (source: 0.1.0, rejected-model fallback, not built).
- **Overlapping speech and interruptions** — actors speaking at the same time; out of scope for 0.1.0 (source: 0.1.0, out of scope).
- **Several users, accounts, online publishing and podcast hosting** — out of scope for 0.1.0 (source: 0.1.0, out of scope).
- **Other operating systems** — only Ubuntu 24.04 on the owner's laptop is tested; the speech software install is not supported on Windows yet; other platforms may build but are not tested (source: 0.1.0, out of scope and known limitation).
- **More languages** — only Italian and English are supported in 0.1.0 (source: 0.1.0, postponed from the business scope).
- **Automatic switching between local and cloud rendering** — cloud rendering stays an explicit per-episode choice (source: 0.1.0, out of scope).
- **Audio input list** — it shows every ALSA pseudo device, not only the real sound cards (source: 0.1.0, known limitation).
- **Actor preview language** — the preview always speaks Italian, whatever the episode language (source: 0.1.0, known limitation).

## Performance

- **Local speed on the owner's laptop** — the generation speed (at most 5 hours of processing per hour of audio, REQ-007) and the memory of the CPU path are unknown until measured on the real machine with the speed check; the measurement decides whether the 0.6B model or cloud rendering is the default for long episodes (source: 0.1.0, known limitation).
- **Speed check input** — the speed check needs a voice or one recorded sentence (source: 0.1.0, known limitation).
- **Takes held in memory** — a take (at most 60 s) is held in memory and written when it stops, to be revisited if memory use on the laptop is a problem (source: 0.1.0, accepted deviation from the architecture plan).

## Quality

- **Voice quality and naturalness** — judged by listening only; the owner listens to the samples after the release (source: 0.1.0, known limitation).
- **Live cloud service behaviour** — the SSH port fields, the instance timer (REQ-013), key scopes, prepaid rules and the image digest must be confirmed against the live Vast.ai service; automated tests use a fake server only (source: 0.1.0, known limitation).
- **Vast.ai credit endpoint** — the credit is read from `/api/v0/users/current/`, an assumption to confirm against the live service (source: 0.1.0, assumption).
- **Upstream facts for training** — sample rate, fine-tuning data keys, 0.6B fine-tuning commands, per-clip language and whether the VoiceDesign reference is a separate checkpoint download must be checked in the vendored upstream code before training is written; the upstream commit is still to choose (source: 0.1.0, architecture open points).
- **Vendored training script** — `sft_12hz.py` is modified (attention option added, TensorBoard removed); re-check it when the upstream commit is chosen (source: 0.1.0, accepted deviation).
- **Live rentals** — one real rental (training) and one live cloud render, each with the owner's approval (source: 0.1.0, delivery phases 2 and 4).
- **First real runs** — in this order: install and speed check on the laptop; then a short trial training with small credit, checking instance destruction, the self-destroy timer, credit and offer fields, and the remote pip install in the pinned image (a sox binary may be needed) (source: 0.1.0, first real-run plan).
- **Disk space for the speech software** — the app refuses to install it below 35 GB free (REQ-004), and the owner's laptop is reported to have about 19 GB free, so the install is blocked there until space is freed (source: 0.1.0, known limitation).
- **Recording sentences repeat parts** — some script sentences repeat parts of others (source: 0.1.0, known limitation).
- **Automated browser test of the page** — the page is checked by hand only (source: 0.1.0, known limitation).
- **Legal checks** — consent validity and the disclosure rules of podcast platforms and the EU artificial-intelligence regulation are the owner's responsibility; the app does not check them (source: 0.1.0, known limitation).
- **Owner acceptance** — the owner's listening test, a real sound-card recording and the laptop speed against REQ-007 are still to be done by the owner (source: 0.1.0, delivery phases).

## Workflow

- **CI runner packages and supply-chain checks** — the Linux build runners need `libasound2-dev`; `cargo-deny` and pinned action versions are to be considered (source: 0.1.0, architecture review).
- **Windows and macOS builds** — they are produced by CI but not compiled or run locally; check the first CI results (source: 0.1.0, known limitation).
- **Workflow clone manifest** — the manifest of the workflow clone holds a hash of the CI workflow file (`.github/workflows/build.yml`) that may now be stale; re-check it (source: 0.1.0, code review).

## Licence

- **Local C runtime** — a third-party C runtime for local rendering is considered only if its licence allows commercial use and it loads fine-tuned checkpoints; its licence is not yet verified (source: 0.1.0, open licence question).

## Not planned

Nothing yet.
