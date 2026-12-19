# Code: modules and patterns

## Layers

`ui` (the native window) calls `app` (use cases), which uses the modules below.
Everything is plain blocking code: the window thread only draws and does quick local
work; anything that waits for the network or a big file runs on a worker thread
(`ui/task`) and long jobs run in the threads of `jobs`.

## Modules

| Module | Does |
|--------|------|
| `launch` | command-line options, one running copy per data folder, wiring, the window launcher |
| `ui` | the window: `editor` (text with a colour per actor, Save text, format change, right-click menu), `edit_actions` (cut, copy, paste, undo and the others), `home` (actors), `voices` (tabs, voice list, saved voices), `record` (the recording step: bar, style row, sentence panel, Record externally), `training` (one line of options, hover texts, Check costs), `rent` (dropdowns filled from offers, Check costs result, offers, price, risk), `encode`, `jobs` (rented machines, costs), `settings`, `task` (work off the window thread) |
| `providers` | the GPU providers: the capability table, a shared HTTP client, and the adapters `gpuai`, `runpod`, `packetai` |
| `app` | use cases: `episodes` (encoding, Save text, reformat), `voices` (recording step, rename, takes without a voice, script download), `cloud` (offers, Check costs, quotes, rented jobs), `offers` (the offer board: one slot per provider, background searches), `instances` (rented machines, catch-up, costs) |
| `choices` | the dropdowns of a rental form: provider fields from the offers, the app's own lists, the best default (the last rental if it still fits, else the cheapest) |
| `text` | plain, YAML and XML readers (with the overlap and interrupt marks and the emotion tag `[cheerful]` / `emotion="cheerful"`, one of the eleven style names), `render` (turns back to text, reformat between formats), normalisation, splitting into sentences |
| `actors`, `settings`, `episode` | saved configuration and episodes |
| `recording` | sound card capture (`device`: only microphones are listed, raw ALSA routes hidden when a named card exists), scripts to read in eleven styles, takes written while recorded; `folder` (the `training-data/<voice name>/` folders: found by voice id, one-time move from `recordings/`, rename, delete), `progress` (completion bar, style colours, next sentence), `script_doc` (the markdown script document of a voice) |
| `audio` | WAV, resampling, clip checks, loudness, MP3 export; `clean` (take cleaning with filters only: high-pass, spectral gate, trim, gain; three streaming passes); `timeline` (where each turn is heard), `decode` (WAV and MP3 from outside), `cut` (cutting at pauses) |
| `imports` | recordings made outside the app: upload, clips, matching to the script, the list of what is still to record |
| `engine` | the speech engine trait and the Python worker process |
| `generation` | one clip per sentence, retries, resume, assembly |
| `training` | the owner's choices, readiness check, upload bundle, download checks, choice of a checkpoint |
| `cloud_render` | rendering missing lines on a rented machine |
| `rental` | life of a rented machine: create, run, resume, destroy and confirm; `record` (state on disk), `transfer` (checked upload and download) |
| `vast`, `ssh` | the `CloudApi` trait every provider implements, with the Vast.ai REST client; `ssh` and `scp` calls |
| `cost` | limits, the owner's choice of machine, `forecast` (Check costs: time in parts and as a range, cost), price quotes to confirm, spending record |
| `voices`, `models` | saved voices (portable folder: `references/<lang>/<style>.wav`, `references.json`, `how-to-load.txt`, every file listed with size and SHA-256, owner-only modes on Unix), backup files; pinned model versions |
| `jobs` | queues, progress, cancel, state on disk; kinds include `Clean` (cleaned copies of saved takes) |
| `python_env` | installation of the speech software |
| `store`, `secrets`, `system`, `error` | files, provider keys, operating system, errors |

## Main patterns

- **Traits at every outside boundary** (`System`, `Keyring`, `Capture`, `EngineFactory`,
  `ShellProvider`, `CloudProvider`, `Downloader`). The real ones are put together in
  `launch::real_parts`; tests put fakes in their place.
- **One trait, four providers.** Vast.ai, GPU.ai, Packet.ai and RunPod all implement
  `CloudApi`. What differs is in one table, `ProviderKind::capabilities` (how a machine
  ends, whether the bill can be read, whether it was checked against the live service),
  and in `rental::onstart` (the start script of each). A provider is used only when its
  key is set. One that lacks the timer or the bill reading, or is unverified, shows the
  risk under the price and needs the owner's confirmation each rental (Vast.ai never
  does). GPU.ai ends a machine at one deadline, the run-time limit plus the window
  rounded up to whole hours; RunPod's pod ends when its script ends; Packet.ai has no
  timer, so only the laptop destroys it and the cost stays an estimate.
- **Quote, then confirm.** A rental needs a quote issued less than ten minutes earlier,
  under unchanged limits. Its worst-case cost is reserved in a ledger before renting.
- **Always destroy.** `rental::Rental::run` destroys the machine on success, error,
  cancel and panic, and reads the list again to confirm it is gone. One exception: the
  remote job finished and its results could not be downloaded. Then it stays, and
  bills, until the owner reconnects (retry) or destroys it.
- **The wait for the download.** Each rental has a waiting time chosen by the owner
  (3 hours unless changed). The maximum run time bounds the job: a machine whose job
  has not finished by then is destroyed. A finished one always waits the whole time,
  even beyond the maximum. The machine writes when its job ended and its own timer
  destroys it, with the key Vast.ai gives the instance, so this holds when the laptop
  is off. The app warns 30 minutes before and lists lost results at the next start.
- **Catch up.** Each rental is written to `jobs/<id>/rental.json` before the machine is
  asked for. At start-up `App::catch_up` finds the machine by its label, follows the
  job again and downloads the results. A resumed job that cannot reach its machine
  keeps it until its time ends. The only machine destroyed at start-up without the
  owner is one whose results are already on the laptop.
- **Verified transfers.** Uploads are checked on the machine with `sha256sum` and
  damaged files sent again; downloads continue from where they stopped and are
  checked here.
- **Estimate and bill.** Amounts computed from price and time are labelled estimates;
  the billed amount is shown next to them once Vast.ai gives it.
- **Imported files are not trusted.** The type comes from the content, the app names
  every file, decoding writes to disk a block at a time and stops at two hours.
- **Turns on a timeline.** A turn marked overlap or interrupt starts half way through
  the one before; the marks do not change any clip, so nothing is rendered again.
- **Takes on disk.** Audio goes to a `.part` file while it is recorded; at start-up
  such files are repaired and kept.
- **Training data folder.** `training-data/<voice name>/` (name rules of actors; unique
  ignoring case, so always one safe path component). The voice is found by the UUID in
  its `set.json` (`recording::folder::locate`, cached in `DataDir`), so a folder renamed
  by hand is found again; two folders with one UUID are refused; a missing folder is
  reported (`.index.json` keeps a copy of each `set.json`), never recreated silently.
  At start-up `recordings/<id>/` moves once to `training-data/<name>/` by rename (never
  copy, never delete; a failed move stays and is listed). Rename: folder, then
  `set.json`, then the trained voice; an interrupted rename is repaired at the next
  look. Deleting a voice marks it deleted and removes the model; its takes stay as
  "takes without a voice" until "Delete takes" is confirmed.
- **Pure progress.** `recording::progress` (bar sections, style colours, first missing
  sentence, minimum 30 per style) and `audio::check::level_histogram` are pure
  functions; the window keeps their result until a take changes.
- **Dropdowns from the offers.** `choices::build` fills provider fields only with the
  values of the offers; the app's own lists fill the rest; a provider field with one
  value or none is read-only ("provider decides: ..."). The default is the last rental
  when it still fits, else the cheapest (ties by reliability). A quote binds the values.
- **Check costs.** `cost::forecast` adds setup, upload (2.5 MB/s, estimate), work and
  download; range 0.7 to 1.5 times; the speed is the one measured on the same GPU model
  (`Config::training_speed`, the old 0.4.0 key read as a fallback) else assumed and
  labelled. It reads offers only: no quote, no create call (tests count creates).
- **Text formats.** `text::render` writes turns in any format; `reformat` refuses when
  the text has errors. Save text writes the buffer atomically and never changes it.
- **Resume by content.** Each sentence clip is named after a hash of text, voice and
  model, so an interrupted or edited episode renders only what is missing.
- **The script document.** `script.md` in the voice's folder lists every sentence under
  a `# <style>: <direction>` heading. Edits outside the app are read back; a line that
  cannot be used is listed as an error, never guessed; the file is rewritten only when
  the owner asks. It is not shown in the recording step: Record externally copies it to
  a place the owner chooses (save dialog).
- **Two queues.** One job at a time on the laptop, one at a time in the cloud.
- **Cleaned copies of takes (0.6.0).** `audio::clean::clean_file(raw, out, free_bytes)` reads the raw
  take three times (survey, filter at unit gain into `<take>.clean.part`, gain into
  `<take>.clean.tmp`, then rename to `<take>.clean.wav`), so memory does not grow with the
  length. The raw take is never written. A take record has `clean: Option<CleanRecord>`
  (file, version, verdict, peaks, gain, trimmed ms); takes saved before 0.6.0 have none.
  `recording::training_path` gives the copy when it exists; `folder::count_wavs` skips
  `*.clean.wav` and `*.clean.part`. `App::request_clean` queues a take and runs one
  `Clean` job that drains the queue; `Config.clean_takes` (default on) turns it off.
  All filter constants are one block at the top of `audio/clean.rs`.
- **Offer board (0.6.0).** `app::offers::Board` keeps, per provider, `Idle/Searching/
  Ready{offers, filter, at}/Failed{message}`, `updating`, a generation and a pending
  request. `App::start_offer_search(filter)` returns at once and runs one thread per
  keyed provider (one search per provider at a time, newest request wins, a stale answer
  is dropped, two starts at least `poll/2` apart = 5 s). `App::search` uses a list from the
  board when it was searched with the same choices and is younger than 10 minutes, else
  it asks the provider (on a worker thread, never the window thread). A 429 is read in
  `providers/http.rs` and `vast.rs`: `Retry-After` up to 30 s is waited, more fails as
  `Error::RateLimited`. The window re-reads shown lists when `Board::version()` changes.

## Text actions in the editor (0.7.1)

The text box does cut, copy, paste, select all, delete, undo and redo itself; `eframe`
needs its `clipboard` feature, or the window has no clipboard at all. `ui::edit_actions`
holds the list of actions of the right-click menu and runs them by sending the text box
the same events the keys send. It also maps Ctrl+Insert and Shift+Insert on Linux and
macOS (Windows does it in the toolkit). A text box that loses the focus to the menu
forgets its selection, so `Edit` keeps it from the right click and puts it back first. A
right click inside the selection, or after an undo, does not move the cursor.

## Emotion tags and the voice folder (0.6.1)

- `text::Turn.emotion` (the style id) flows through `split::Segment` to `generation::Line.emotion`; the clip key adds the style only for tagged lines, so untagged keys are those of 0.6.0.
- At install (`training::choose`), `voices::choose_references` picks per language and style the usable take of 3 to 10 s closest to 6 s (the earlier on a tie) and copies its cleaned audio to `references/`; `voices::style_set` reads them back.
- `generation::ResolvedVoice::emotion` gives the engine an `engine::Emotion` (style name and, when the voice has the clip, a `StyleReference`); without a clip the default voice is used and the render log counts these lines (never their text). `speech.py` imitates the clip with the base model for trained voices and appends the style to the description for design voices.
- `cloud_render::build_bundle` writes `emotion`, `reference`, `reference_text`, `reference_model` on each tagged line and copies the clip it uses.
- Tests: `tests/guides.rs` reads the README table of contents, the Usage link and the guides; the example blocks (opened by three backticks and `example`) of `docs/script-guide.md` are parsed by `text::tests`.

## No server

The app opens no port and no web page (`tests/no_listener.rs` checks the sources).
The only network traffic is to the providers the owner has set a key for, to download
models, and over SSH to a rented machine. Imports are limited to 512 MB, copied in
pieces under a new identifier after a check of their first bytes.
