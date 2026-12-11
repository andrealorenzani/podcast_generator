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
| `ui` | the window: `editor` (text with a colour per actor), `home` (actors), `voices` (recording, imports, the script document), `training`, `rent` (offers, price, risk), `encode`, `jobs` (rented machines, costs), `settings`, `task` (work off the window thread) |
| `providers` | the GPU providers: the capability table, a shared HTTP client, and the adapters `gpuai`, `runpod`, `packetai` |
| `app` | use cases: `episodes` (encoding), `voices` (recording), `cloud` (offers, quotes, rented jobs), `instances` (rented machines, catch-up, costs) |
| `text` | plain, YAML and XML readers (with the overlap and interrupt marks), normalisation, splitting into sentences |
| `actors`, `settings`, `episode` | saved configuration and episodes |
| `recording` | sound card capture, scripts to read in eleven styles, takes written while recorded; `script_doc` (the markdown script document of a voice) |
| `audio` | WAV, resampling, clip checks, loudness, MP3 export; `timeline` (where each turn is heard), `decode` (WAV and MP3 from outside), `cut` (cutting at pauses) |
| `imports` | recordings made outside the app: upload, clips, matching to the script, the list of what is still to record |
| `engine` | the speech engine trait and the Python worker process |
| `generation` | one clip per sentence, retries, resume, assembly |
| `training` | the owner's choices, readiness check, upload bundle, download checks, choice of a checkpoint |
| `cloud_render` | rendering missing lines on a rented machine |
| `rental` | life of a rented machine: create, run, resume, destroy and confirm; `record` (state on disk), `transfer` (checked upload and download) |
| `vast`, `ssh` | the `CloudApi` trait every provider implements, with the Vast.ai REST client; `ssh` and `scp` calls |
| `cost` | limits, the owner's choice of machine, price quotes to confirm, spending record |
| `voices`, `models` | saved voices, backup files; pinned model versions |
| `jobs` | queues, progress, cancel, state on disk |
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
- **Resume by content.** Each sentence clip is named after a hash of text, voice and
  model, so an interrupted or edited episode renders only what is missing.
- **The script document.** `script.md` in the voice's folder lists every sentence under
  a `# <style>: <direction>` heading. Edits outside the app are read back; a line that
  cannot be used is listed as an error, never guessed; the file is rewritten only when
  the owner asks. Opening it uses the identifier of the voice, never its name.
- **Two queues.** One job at a time on the laptop, one at a time in the cloud.

## No server

The app opens no port and no web page (`tests/no_listener.rs` checks the sources).
The only network traffic is to the providers the owner has set a key for, to download
models, and over SSH to a rented machine. Imports are limited to 512 MB, copied in
pieces under a new identifier after a check of their first bytes.
