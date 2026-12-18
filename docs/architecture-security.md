# Security model

Back to the [architecture overview](architecture.md). The app is for one owner on one laptop; the main assets are the provider keys (money), the owner's voice and recordings (privacy) and the owner's disk.

## Assets and trust

| Asset | Who may see it | Where it lives |
|---|---|---|
| Provider API keys (Vast.ai, GPU.ai, Packet.ai, RunPod) | The owner's session only | System keyring, else a `0600` file in the data folder; never in logs, job files, rented machines or the window after saving |
| Recordings and voice models | The owner; the rented machine only during a job (REQ-015) | Data folder; voice folder `0700`, its files `0600` (0.6.1); see [voice folder](architecture-voice-folder.md) |
| Episode text and `script.md` | The owner; the rented machine only for cloud rendering | Data folder |
| Instance key or one-off public key (per rental) | The job; the rented machine (its own instance only) | Job file, mode `0600` |
| Imported recordings | The owner; the laptop only (transcript check runs locally) | Data folder, `recordings/<voice>/<lang>/imports/` |
| Results on the rented machine | The owner; the rented machine only until the download window ends | No storage account; see [download window](architecture-cloud-storage.md) |

Trusted: the laptop OS account, the Python environment pinned by the app, the owner's accounts at the providers. Not trusted: the rented machine and its host, downloaded files until their hash is checked, the content of `script.md` and of imported files until they are parsed.

## Attack surface (0.4.0)

- The app opens **no network listener**: no port, no server, no browser. The Host, Origin and session-token checks of 0.1.0 to 0.3.0 and the loopback API limits are removed with the web layer (ADR-050). Other programs on the laptop cannot call the app.
- Outbound HTTPS only: the four provider APIs (only those with a key set), the one-time downloads (uv, Python packages, model weights). No telemetry.
- The window reads only the files the owner picks in the file dialog, the data folder and the voice's `script.md`.
- 0.6.0 (planned): offer searches run on background threads and are read-only, over HTTPS only, with no key in their messages; take cleaning is local (no network), see [cleaning](architecture-cleaning.md) and [offers](architecture-offers.md).

## Threats and controls

| Threat | Control |
|---|---|
| Key leakage through logs, errors or the screen | `secrets` types have a redacting `Debug` and no `Display`; the key fields are masked; after saving the field is cleared and shows "set"; logs record IDs and counts only; provider error text passes a filter that removes `Authorization` values |
| Key sent to the rented machine | Only the instance's own key, the one-off public key or, for Packet.ai, the owner's standing account public key is placed on the machine; no provider API key is ever in the start script, the environment or a file there (REQ-105, REQ-114) |
| Key in a repository, release or archive | The data folder is refused inside a git project; `*.key` and `vast.key` are in `.gitignore`; the secret scan of the release gate refuses key-like strings (including the four providers' formats) in sources, docs, releases and archives (ADR-035, test `no_provider_key_in_sources_docs_or_archives`) |
| Git-ignored comparison published by accident | Ignored by `.gitignore`; release snapshots must skip ignored files (open risk R-S26) |
| Command injection through host names, IDs or file names | No shell: `ssh`, `scp` and the desktop launcher get argument lists or quoted values; host and port come from the provider and are validated; IDs are UUIDs; `open` receives only paths built from UUIDs |
| Path traversal | Paths are built from UUIDs only; import copies the chosen file under a new name; archives reject absolute paths, `..`, links and devices and extract to a temporary folder first |
| Hostile or huge input text | Episode text limited to 1 MB and 5,000 turns; parsers return errors, never panic; XML parser with no external entities or DTD; `script.md` parsed as plain text, never rendered as HTML, links and images not followed |
| Hostile or huge file chosen for import | 512 MiB per file, streamed to disk; type from magic bytes, never from the file name; a non-audio file is refused; decoding stops at 2 hours (ADR-043) |
| Malicious media decoded in the app | Pure-Rust decoder (`symphonia`, `mp3` feature only); truncated or garbage input is an error, never a panic; fuzzing is future work |
| Malicious download (uv, model, package) | `uv` binary pinned by version and SHA-256; Python packages locked with hashes; model weights pinned to a revision and checked by SHA-256; checkpoints checked before use |
| Changed remote code | The start script is a fixed template with deadline arguments only; the image is pinned by digest; the vendored training scripts are in the repository |
| Rented machine keeps data | Owner's warning and consent (REQ-015); only the needed files are uploaded; destruction confirmed through the provider; the host may keep copies (accepted, stated to the owner) |
| Unwanted rental or cost overrun | Quote with TTL bound to price, window and limits; spending ledger checked before a quote is accepted; the provider's maximum price is set at creation where the API allows it (GPU.ai); the run-time limit enforced by the job and by the instance's own deadline; destroy when the work ends and the download is checked; worst case price x (run-time limit + window) reserved in the ledger; leftover scan at start-up |
| Provider without a destroy timer or cost reading (0.4.0) | The rental screen says so and needs the owner's confirmation of the risk (REQ-112); Packet.ai (no timer, no cost reading) and GPU.ai (one deadline shared by run time and window) need the owner's confirmation before each rental; RunPod until its live check (see [providers](architecture-providers.md)) |
| Provider timer that does not fire | Each provider's timer is confirmed on its live service by the owner before the provider is called "verified"; tests use fake servers; the rental screen shows the status of the check |
| Result destroyed before the owner has it | The machine is destroyed only after every file's SHA-256 matches the remote `sha256sum`; the deadline ends the machine at its time regardless (accepted cost of the design); the owner is warned 30 minutes before the end while the app runs; the start-up list shows expired results |
| Credential given to the rented machine | Only the instance's own key or the one-off public key; no storage credential exists |
| Forgotten rented machine after the app is closed | Catch-up at start-up for every provider; idle flag; the provider's deadline; the owner's choice to destroy is never bypassed |
| Estimated cost shown as a real bill | Figures are labelled "estimate" until read from the provider's billing data; the currency and unit of each provider are shown with the figure |
| Partial or corrupted download | Resume by byte offset; SHA-256 checked per file against the remote `sha256sum`; three attempts, then the job fails with a message |
| Malicious launcher entry | The Linux entry is written by the app to the user's applications folder with the path of the running binary, quoted; it contains no user text. The macOS bundle and the Windows shortcut are built by CI from the same sources and are unsigned (Gatekeeper and SmartScreen warn; R-S34) |
| Non-owner voice imported without consent | The consent record of REQ-038 is required before the first import of another person's voice |
| Disk filling up | Free space checked before install (35 GB, REQ-004) and before each job; a job stops with a clear message below 5 GB |
| Supply chain of the window toolkit | `eframe` built without `accesskit` (which brings `zbus` 5 through `accesskit_unix`); a `cargo tree -i zbus` check in the gate (ADR-046, T65); `cargo deny` as before |

## Secrets

- Each key is entered once in Settings (one field per provider, masked), stored with the keyring under its provider's entry, and shown only as "set" or "not set". The window never shows a key back.
- If no keyring service is available (headless or minimal desktop), each key goes into its own `0600` file in the data folder. The app tells the owner which storage is used.
- The data folder can be moved with `--data-dir`; the app refuses a data folder that lies inside a folder with a `.git` entry, so no key is written into a project.
- Tests use a fake keyring and a temporary folder; no real key is needed.
- Provider accounts (0.4.0): GPU.ai receives one labelled one-off public key on the owner's account per rental, removed after the destroy is confirmed or at catch-up; Packet.ai uses the owner's standing account key, set up once by the owner; no other write to a provider account.

## Cost safety (technical side of REQ-010..014, REQ-106, REQ-110..112)

- Quote first: `quote_id`, provider, offer, price per hour, maximum hours, download window, estimated total and worst case (or "no upper bound known" for Packet.ai), the risk confirmation where REQ-112 needs it, expiry 10 minutes. A start with an expired or changed quote is refused; the offer is read again before the create call and a higher price refuses the start.
- Limits from Settings (default 0.60 USD per hour, 6 hours, 6 USD per job; assumptions until the owner changes them). Offers above the price limit are not listed.
- Spending: each job reserves `price x (maximum hours + window)` before it starts; the reservation is replaced by the real amount at the end. A new rental is refused when the spending limit would be exceeded.
- Destroy: on error, cancel, at the run-time limit (unfinished job only) and after the last SHA-256 check of a downloaded result; then the provider's list is read until the instance is absent. If destroy fails, the app retries and keeps the instance on the start-up list.
- Timers per provider (see [providers](architecture-providers.md)): Vast.ai the instance key destroys its own instance; RunPod the start script ends the container and `terminateOnExit` deletes the pod; GPU.ai one server deadline at the run-time limit plus the window (whole hours), shown in the quote; Packet.ai none, the laptop destroys the machine alone.
- Cost reading: Vast.ai charges (billed label only after the live check), RunPod billing per pod in USD, GPU.ai usage in cents (currency to confirm); Packet.ai has none: its figures stay estimates and its rentals need the owner's confirmation.

## Privacy

- Recordings, scripts and episode text stay on the laptop unless a cloud job is started. The consent of the owner for the upload is asked before the first rental of each provider (REQ-015).
- Logs hold no recording or episode text.
- Imported recordings and the transcript check stay on the laptop.
- No telemetry, no accounts, no network calls except the providers the owner has keyed, the one-time downloads and nothing else.
- Episode generator (0.7.0, development tool, not in the app): actor files and the discussion record stay in the git-ignored `podcast_secret_files/`; actor personas and topic go to the model, web searches carry topic terms only ([architecture-episodes.md](architecture-episodes.md)).

## Supply chain and licences

- `Cargo.lock` is committed. The licence allow-list for crates and Python packages: MIT, Apache-2.0, BSD, ISC, MPL-2.0, LGPL-3.0 (compatible with GPL-3.0), Zlib. Anything else (for example non-commercial model licences) is rejected.
- Model weights and their licence are checked on the model page before each new model is added (Qwen3-TTS Base and VoiceDesign: Apache-2.0 according to the upstream release; to be checked again before the first download).
- `cargo deny check` (licences and advisories) runs in the release gate; `cargo-deny` is MIT or Apache-2.0.
- 0.3.0: the audit flagged `zbus` 5 (RUSTSEC-2026-0370, 0371, 0372; no known vulnerability) through `keepawake` and the earlier keyring store; removed (ADR-046, ADR-048). No advisory is ignored.
- 0.4.0: `eframe` without its default `accesskit` feature; the gate checks that `zbus` 5 does not come back through the window toolkit.
- 0.4.0: the bundled fonts' licences are checked before release (open point R-S25); `pulldown-cmark` and `egui-file-dialog` are MIT.
- `symphonia` is MPL-2.0 (file-level copyleft, compatible with GPL-3.0).
- Pinned GitHub Actions versions are still a later change through the workflow.
