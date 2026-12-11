# Code: modules and patterns

## Layers

`web` (HTTP) calls `app` (use cases), which uses the modules below. Only `web` is
asynchronous; everything else is plain blocking code, and long tasks run in the threads
of `jobs`.

## Modules

| Module | Does |
|--------|------|
| `launch` | command-line options, one running copy per data folder, wiring |
| `web`, `web/api` | server on 127.0.0.1, request checks, JSON API |
| `app` | use cases: `episodes` (encoding), `voices` (recording), `cloud` (offers, quotes, rented jobs), `instances` (rented machines, catch-up, costs) |
| `text` | plain, YAML and XML readers, normalisation, splitting into sentences |
| `actors`, `settings`, `episode` | saved configuration and episodes |
| `recording` | sound card capture, scripts to read in eleven styles, takes written while recorded |
| `audio` | WAV, resampling, clip checks, loudness, MP3 export |
| `engine` | the speech engine trait and the Python worker process |
| `generation` | one clip per sentence, retries, resume, assembly |
| `training` | the owner's choices, readiness check, upload bundle, download checks, choice of a checkpoint |
| `cloud_render` | rendering missing lines on a rented machine |
| `rental` | life of a rented machine: create, run, resume, destroy and confirm; `record` (state on disk), `transfer` (checked upload and download) |
| `vast`, `ssh` | Vast.ai REST client; `ssh` and `scp` calls |
| `cost` | limits, the owner's choice of machine, price quotes to confirm, spending record |
| `voices`, `models` | saved voices, backup files; pinned model versions |
| `jobs` | queues, progress, cancel, state on disk |
| `python_env` | installation of the speech software |
| `store`, `secrets`, `system`, `error` | files, API key, operating system, errors |

## Main patterns

- **Traits at every outside boundary** (`System`, `Keyring`, `Capture`, `EngineFactory`,
  `ShellProvider`, `CloudProvider`, `Downloader`). The real ones are put together in
  `launch::real_parts`; tests put fakes in their place.
- **Quote, then confirm.** A rental needs a quote issued less than ten minutes earlier,
  under unchanged limits. Its worst-case cost is reserved in a ledger before renting.
- **Always destroy.** `rental::Rental::run` destroys the machine on success, error,
  cancel and panic, and reads the list again to confirm it is gone. The machine also
  carries its own timer. Two exceptions: the owner chose to keep it, or the remote job
  finished and its results could not be downloaded. Then it stays, and bills, until
  the owner presses Reconnect (retry) or Destroy, or the time limit.
- **Catch up.** Each rental is written to `jobs/<id>/rental.json` before the machine is
  asked for. At start-up `App::catch_up` finds the machine by its label, follows the
  job again and downloads the results. A resumed job that cannot reach its machine
  keeps it too, because it may hold results.
  Nothing is destroyed at start-up without the owner.
- **Verified transfers.** Uploads are checked on the machine with `sha256sum` and
  damaged files sent again; downloads continue from where they stopped and are
  checked here.
- **Estimate and bill.** Amounts computed from price and time are labelled estimates;
  the billed amount is shown next to them once Vast.ai gives it.
- **Takes on disk.** Audio goes to a `.part` file while it is recorded; at start-up
  such files are repaired and kept.
- **Resume by content.** Each sentence clip is named after a hash of text, voice and
  model, so an interrupted or edited episode renders only what is missing.
- **Two queues.** One job at a time on the laptop, one at a time in the cloud.

## Requests

The server accepts only its own `Host`. Changes also need the right `Origin` and a
token that is new at every start and written into the page. Bodies are limited to 2 MB.
