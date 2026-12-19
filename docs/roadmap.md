# Roadmap

Improvements and known limits for future versions, grouped by area. Each item names the version it came from.

## Features

- **Live check of cleaned takes** — listen to the cleaned takes against the raw ones and tune the target loudness window (source: 0.6.0, risk R28).
- **Cleaning of older takes** — only when the owner asks: a reprocess button for takes recorded before 0.6.0, with a before and after listen; no button exists yet (source: 0.6.0, postponed from the 0.6.0 request).
- **Cleaning queue kept across restarts** — the take cleaning queue is in memory, so cleaning not finished when the app closes is not resumed; keep the queue on disk (source: 0.6.0, known limitation).
- **Cleaning progress and stop** — show the take cleaning progress and a stop button beyond the job card (source: 0.6.0, postponed from the 0.6.0 request).
- **Noise verdict for takes** — when a take has no quiet pause to measure the background noise, the cleaning says so and does not reduce the noise; the recording step should show this, and REQ-137 should list it (source: 0.6.0, code review).
- **Encoding popup wording** — rename "Send to Vast.ai" in the encoding popup to "Send to a provider" (source: 0.6.0, postponed from the 0.6.0 request).
- **Per-style audio for described voices** — a voice described in words has no trained model, so an emotion tag does not change its audio; give each style its own reference through the design model or the Design at render time (source: 0.6.1, known limitation).
- **Style clips for older voices** — voices made before 0.6.1 have no per-style reference clips, so their tags use the default voice; rebuild the clips from the takes when they still exist (source: 0.6.1, known limitation).
- **Live check of emotion tags and cloning** — verify live and by listening the effect of the tags on trained voices, the memory needed by the base model next to the checkpoint, and cloning from clips of 3 to 10 seconds (source: 0.6.1, owner check).
- **Remote render on a real machine** — the remote render path has not been run on a real machine yet (source: 0.6.1, known limitation).
- **Encryption of the voice folder** — the trained voice folder is kept unencrypted at rest, readable only by its owner (source: 0.6.1, REQ-147).
- **Background offer search on other providers** — live search on a provider other than Vast.ai needs the owner's approval and rate limits (source: 0.6.0, REQ-115 and D81, risk R29).
- **Rich text formatting in the episode editor** — bold, colours and other formats are out of scope; the text stays plain and the format is set by the turn syntax (source: 0.7.1, business decision D101).
- **Drag and drop in the episode editor** — moving text by dragging is out of scope for the standard text actions (source: 0.7.1, business scope of REQ-157).
- **Owner check of the editor actions** — the owner checks on his laptop copy and paste with another program, Ctrl+Insert and Shift+Insert, the right-click menu, and undo after a format change (source: 0.7.1, owner check of REQ-157).
- **Selection highlight after a right click** — the highlight is not drawn while the right-click menu has focus; the selection itself is kept (source: 0.7.1, known limitation).
- **Size cap for pasted text in the episode editor** — a very large paste (tens of MB) can freeze the editor; no cap is set in 0.7.1, the limit is a product choice (source: 0.7.1, architecture risk R-X5).

- **Chatterbox Multilingual fallback** — a second local speech model, used only if Qwen3-TTS does not satisfy the owner; its licence (MIT) and Italian quality must be checked first (source: 0.1.0, rejected-model fallback, not built).
- **Several users, accounts, online publishing and podcast hosting** — out of scope for 0.1.0 (source: 0.1.0, out of scope).
- **Other operating systems** — only Ubuntu 24.04 on the owner's laptop is tested; the speech software install is not supported on Windows yet; other platforms may build but are not tested (source: 0.1.0, out of scope and known limitation).
- **More languages** — only Italian and English are supported in 0.1.0 (source: 0.1.0, postponed from the business scope).
- **Automatic switching between local and cloud rendering** — cloud rendering stays an explicit per-episode choice (source: 0.1.0, out of scope).
- **Audio input list** — it shows every ALSA pseudo device, not only the real sound cards (source: 0.1.0, known limitation).
- **Actor preview language** — the preview always speaks Italian, whatever the episode language (source: 0.1.0, known limitation).
- **Training parameters behind the presets** — the detail presets (quick, standard, detailed, maximum) need their epochs, checkpoints and other training settings fixed by measurement, because the time and cost shown to the owner depend on them (source: 0.2.0, training questions plan).
- **Per-line emotion tag in the editor** — each script line gets an emotion tag passed to the speech model; first check whether the upstream model accepts an instruction input. Emotions are recorded from 0.2.0, the tag comes later (source: 0.2.0, owner decision, architecture plan).
- **Overlap cut-point marks** — the overlap and interruption marks are built; choosing the exact cut position of an interruption is postponed: the cut is at the middle of the previous turn (business decision D42) (source: 0.3.0, postponed from the 0.3.0 request).
- **Screen reader access** — the 0.4.0 native window has no accessibility support (screen readers); add it once the window is in use, and give the recording step an accessibility tree (source: 0.4.0, architecture future work; recording step from 0.5.0, architecture future work).
- **Per-sentence tone mark** — a tone mark on each sentence of a script, after the 0.4.0 emotional styles (source: 0.4.0, architecture future work).
- **Microphone detection rule** — the audio list shows only input devices by name prefixes; a microphone whose name matches none of the raw-name prefixes can still pass the filter, so the rule needs refining (source: 0.5.0, business REQ-123).
- **Forecast-time model for Check costs** — the forecast time to complete a training or cloud render needs a model based on the chosen options and files (source: 0.5.0, business REQ-131).
- **Training speed setting** — the speed setting changes to `training_speed` with `gpu` and `hours_per_epoch` fields (source: 0.5.0, architecture future work).

- **Emotion tag rendering depends on the voice model** — how audible a tag is depends on the voice model and is judged by listening; the tag needs a check on real voices (source: 0.6.1, business R30). Cloning with 3-10 s style clips and the style word in the instruction for voice-description actors are untested too (source: 0.6.1, architecture future work).
- **Voice folder size and install time** — about 25 MB more per voice folder and an install under 2 s are estimates; check them at the first real use (source: 0.6.1, architecture future work).
- **Loading the portable voice folder outside the app** — the trained model is saved in a form reusable outside the app (REQ-146); a loader or documented steps are still to be written (source: 0.6.1, owner's request).
- **Optional encryption of the voice folder** — the folder is only readable by the owner (REQ-147); encrypting the model at rest is an option, not yet decided (source: 0.6.1, business D88 and R31). A candidate is a key in the OS keyring, which conflicts with loading the folder outside the app; the owner decides.
- **Style references for voices trained before 0.6.1** — those voices have no style reference clips, so tagged lines fall back to the default reference; a later step can cut the clips from the training takes when they still exist (source: 0.6.1, architecture future work).

## Episodes

- **Live dry run of the episode command** — in 0.7.0 the continuation of a started actor with SendMessage, the cost per episode and the context growth were not measured; run one short episode, check that a continued actor keeps its context (if not, the command must stop and report), and record the numbers before the caps and model choices below (source: 0.7.0, untested after the build).
- **Episode length bound** — the 1 to 180 minute range is the engineer's default for 0.7.0; confirm or change it after the first live runs (source: 0.7.0, build default).
- **Floor and interrupt rules of the episode loop** — the command leaves the choice of the next speaker and of interruptions to the loop; the helper enforces only the 60-word limit per turn and one interrupt per actor in four turns; add rules only if live runs need them (source: 0.7.0, build deviation).
- **Script check stricter than the app** — the episode helper refuses an unknown actor and any square bracket in the text, where the app only warns about an unknown actor; align the two after a live run (source: 0.7.0, build deviation).
- **Resume an unfinished episode** — an episode generation stopped by a crash or a closed session cannot be resumed in 0.7.0; keep the discussion record so the run can continue (source: 0.7.0, postponed from the 0.7.0 request, REQ-149 to REQ-156 scope).
- **Cost and length caps for episodes** — about 1,000 resumed messages per 20-minute episode with three actors (estimate); no cost cap and no maximum length in 0.7.0; set them after the cost of a real episode is measured (source: 0.7.0, risk and out of scope).
- **Tune the speaking rate of episodes** — the length estimate uses 130 words per minute with a 10% tolerance; tune the rate after real episodes (source: 0.7.0, REQ-154 estimate).
- **Context growth of long episodes** — each actor keeps its context to the end, so long episodes grow it; set a cap after measurement (source: 0.7.0, architecture future work).
- **Cost of the episode loop model** — the model the loop runs on sets the cost of every resumed message; choose it after measuring a real episode (source: 0.7.0, architecture future work).
- **YAML or XML episode output** — the episode script is plain text in 0.7.0; a YAML or XML output is a later step (source: 0.7.0, architecture future work).
- **Fact checking of episodes** — out of scope in 0.7.0; a later step could check the facts the actors state (source: 0.7.0, architecture future work).
- **Owner acceptance of episodes** — after a live run, check that the discussion is readable, that the facts stated by the actors were checked, and that the script opens in the app without error (source: 0.7.0, owner acceptance plan).

## Performance

- **Editor speed** — the editor's speed is unmeasured: the 16 ms target for 1,000 turns has not been measured; measure it with the native window (source: 0.4.0, architecture future work).
- **Local speed on the owner's laptop** — the generation speed (at most 5 hours of processing per hour of audio, REQ-007) and the memory of the CPU path are unknown until measured on the real machine with the speed check; the measurement decides whether the 0.6B model or cloud rendering is the default for long episodes (source: 0.1.0, known limitation).
- **Speed check input** — the speed check needs a voice or one recorded sentence (source: 0.1.0, known limitation).
- **Cost of long jobs** — longer recordings and detailed training presets can cost more than the 6 USD per job default, which then blocks the job until the owner raises it in Settings; the default may need a new value after measurement (source: 0.2.0, risk).
- **Take length cap** — a take is capped at 60 s and a recording has no total limit; revisit the cap if long takes are needed (source: 0.2.0, accepted deviation).
- **Estimate constants** — the setup time, the epoch factor, the 15-minute idle limit and the 30 sentences per style and language are estimates until the first trial run; the trial run replaces them with measured values (source: 0.2.0, architecture plan).
- **Speed table per GPU model** — the training speed is one table per GPU model, to be measured (source: 0.5.0, architecture future work).
- **Measured upload speed** — the 2.5 MB/s upload speed and the render upload size used by Check costs are estimates; replace them with measured values (source: 0.5.0, architecture future work).
- **Instant offers refresh** — the refreshed offer list reaches the screen at the existing one-second repaint; a repaint request from the search thread would show it at once (source: 0.6.0, code review).
- **Cleaning speed and memory** — the time and the memory of take cleaning on the owner's laptop are unmeasured; measure them with a long take and set the limits from the result (source: 0.6.0, architecture future work).

## Quality

- **Voice quality and naturalness** — judged by listening only; the owner listens to the samples after the release (source: 0.1.0, known limitation).
- **Live cloud service behaviour** — the SSH port fields, the instance timer (REQ-013), key scopes, prepaid rules and the image digest must be confirmed against the live Vast.ai service; automated tests use a fake server only (source: 0.1.0, known limitation).
- **Vast.ai credit endpoint** — the credit is read from `/api/v0/users/current/`, an assumption to confirm against the live service (source: 0.1.0, assumption).
- **Upstream facts for training** — sample rate, fine-tuning data keys, 0.6B fine-tuning commands, per-clip language and whether the VoiceDesign reference is a separate checkpoint download must be checked in the vendored upstream code before training is written; the upstream commit is still to choose (source: 0.1.0, architecture open points).
- **Vendored training script** — `sft_12hz.py` is modified (attention option added, TensorBoard removed); re-check it when the upstream commit is chosen (source: 0.1.0, accepted deviation).
- **Live rentals** — one real rental (training) and one live cloud render, each with the owner's approval (source: 0.1.0, delivery phases 2 and 4).
- **First real runs** — in this order: install and speed check on the laptop; then a short trial training with small credit, checking instance destruction, the self-destroy timer, credit and offer fields, and the remote pip install in the pinned image (a sox binary may be needed) (source: 0.1.0, first real-run plan).
- **Offer fields and cost from Vast.ai** — GPU memory, disk, host reliability, location and the cost per instance must be confirmed against the live API or CLI (source: 0.2.0, REQ-091 and REQ-094 assumptions).
- **Vast.ai live checks before the first rental** — the billing endpoint path and fields, the units of offer memory, disk and storage price, the SSH port fields, the on-instance timer and the key format for the secret scan must be confirmed against the live service, with the owner's approval (source: 0.2.0, architecture live-check list).
- **Result lost when the download window ends** — a finished result waits on the rented machine only for the download window (preset 3 hours, asked per job); if the laptop is off or the app closed then, the machine destroys itself and the result is lost; the app warns 30 minutes before the end while it runs (source: 0.3.0, owner decision; the owner accepted the cost).
- **Owner acceptance after 0.2.0** — one real training with the new questions, a closed-app catch-up, one cloud render with a chosen offer, and a check that no instance is left; live steps with the owner's approval (source: 0.2.0, owner acceptance plan).
- **Cloud estimate model size** — the rough cloud estimate at the top of the encoding popup uses the model size in Settings, while the offers and the price use the voice's own model; make them agree (source: 0.2.0, code review).
- **Crash during a download** — a crash of the app while a result is downloading still destroys the rented machine; a failed download inside a running app keeps it (source: 0.2.0, known limitation).
- **Home folder as a git repository** — when the home folder is itself a git repository, the default data folder is refused; use `--data-dir` outside any repository until the rule is refined (source: 0.2.0, known limitation).
- **Disk space for the speech software** — the app refuses to install it below 35 GB free (REQ-004), and the owner's laptop is reported to have about 19 GB free, so the install is blocked there until space is freed (source: 0.1.0, known limitation).
- **Recording sentences repeat parts** — some script sentences repeat parts of others (source: 0.1.0, known limitation).
- **Legal checks** — consent validity and the disclosure rules of podcast platforms and the EU artificial-intelligence regulation are the owner's responsibility; the app does not check them (source: 0.1.0, known limitation).
- **Owner acceptance** — the owner's listening test, a real sound-card recording and the laptop speed against REQ-007 are still to be done by the owner (source: 0.1.0, delivery phases).
- **Owner acceptance after 0.3.0** — one real training with a download and destruction at once, one case of a download window ending with the laptop off, one cloud render, one external recording import, one listened overlap render, and a check that no instance is left; live steps with the owner's approval (source: 0.3.0, owner acceptance plan).
- **Owner acceptance after 0.4.0** — live, with the owner's approval: one rental and destruction on each new provider (GPU.ai, Packet.ai, RunPod), a check that no instance is left (for Packet.ai, that nothing bills after destroy), and a check of the window screen by screen on a real display (source: 0.4.0, owner acceptance plan).
- **In-app audio preview** — audio previews open in the system player; a player inside the window would keep the work in one place (source: 0.4.0, known limitation).
- **Recording script reader** — the hand-written markdown reader handles only `- ` list items; extend it only if the scripts need more (source: 0.4.0, known limitation).
- **Download window extension** — a heartbeat that extends the download window while a download runs, with a cost cap (source: 0.3.0, architecture future work).
- **Fuzzing of untrusted input** — the MP3 and WAV decoders for imported clips and the markdown reader for scripts read untrusted files and are to be fuzzed (source: 0.3.0, architecture future work; markdown reader added in 0.4.0).
- **Live checks per rental provider** — with the owner's approval, check GPU.ai, Packet.ai and RunPod on the live service (the end of the machine, the SSH path, the cost reading); after the checks, drop the RunPod and GPU.ai confirmations before each rental (source: 0.4.0, architecture future work).
- **Packet.ai SSH connection** — the schema of the connection call is unverified; if the live check fails, Packet.ai is not offered (source: 0.4.0, architecture future work).
- **GPU.ai billing start and cost unit** — whether billing starts before `running`, and the currency of `cost_cents`, are unverified (source: 0.4.0, architecture future work).
- **Live checks for 0.3.0** — the on-machine destroy timer, the speech recogniser on real imported recordings (pause and match thresholds are estimates) and sleep blocking on macOS and Windows (never run) must be verified on real machines (source: 0.3.0, live-check list).
- **Download cut at the end of the window** — a download still running when the window ends is cut and its result is lost; the way to keep it (wait for the download, or extend the window) is to be decided (source: 0.3.0, known limitation).
- **Owner acceptance of 0.5.0** — live on the owner's laptop: the recording screens and the microphone list on ALSA; one training resumed after closing the app; one Check costs estimate against the amount billed; save and download dialogs on macOS and Windows are checked by CI only, so a manual check follows when a machine is available (source: 0.5.0, owner acceptance and architecture future work).
- **Owner acceptance after 0.6.0** — the owner listens to the cleaned takes against the raw ones (see Live check of cleaned takes) and tunes the loudness window; one live offer search on a provider other than Vast.ai, with the owner's approval (see Background offer search on other providers); a check that no instance is left (source: 0.6.0, owner acceptance plan).

- **Owner acceptance of the emotion tag by listening** — the owner listens to tagged turns on a trained voice and judges the emotional style (source: 0.6.1, business R30).

- **Keyring crate version** — `Cargo.toml` says `keyring-core` 1.0.0 while `Cargo.lock` and ADR-048 use 1.1.0; align the requirement and the record with the locked version (source: 0.7.1, dependency check).

## Packaging

- **Per-user installers** — installers for macOS, Windows and Linux for each user, after the 0.4.0 launchers (desktop entry, application bundle, shortcut) (source: 0.4.0, architecture future work).
- **Windows shortcut target** — the shortcut targets the executable file name only and may not resolve after the archive is unzipped; use a path that survives unzipping (source: 0.4.0, known limitation).
- **Code signing** — signed macOS and Windows builds; deferred for its cost (source: 0.4.0, architecture future work; macOS and Windows builds are unsigned in 0.4.0).

## Workflow

- **Episode helper tests on Windows** — the episode helper tests are Unix only; CI on Windows must skip them (source: 0.7.0, architecture future work).
- **Release snapshot skips ignored files** — the release snapshot script must skip git-ignored files, so the provider comparison does not enter `releases/` (source: 0.4.0, architecture future work).
- **Largest files** — `ui/voices.rs`, `app/cloud.rs`, `imports.rs` and `rental.rs` are to be split at the release pass (source: 0.4.0, code review).
- **Server crates kept for tests** — `axum` and `tokio` remain dev-dependencies for the fake Vast.ai server; replace them with a lighter test double if they become a burden (source: 0.4.0, known limitation).
- **CI action pinning** — pinning the CI action versions is to be considered (source: 0.1.0, architecture review). The Linux build runners install `libasound2-dev` and `libdbus-1-dev`, and `cargo deny check` runs in CI (source: 0.3.0, delivered).
- **Windows and macOS builds** — they are produced by CI but not compiled or run locally; check the first CI results (source: 0.1.0, known limitation).
- **Document name for the download window** — rename `docs/architecture-cloud-storage.md` to `docs/architecture-download-window.md`, with its links and the architect's index (source: 0.3.0, documentation review).

## Licence

- **Bundled font licences** — the fonts bundled with the native window are to be checked before release (source: 0.4.0, architecture future work).
- **Local C runtime** — a third-party C runtime for local rendering is considered only if its licence allows commercial use and it loads fine-tuned checkpoints; its licence is not yet verified (source: 0.1.0, open licence question).

## Not planned

Nothing yet.
