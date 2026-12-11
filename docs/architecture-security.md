# Security model

Back to the [architecture overview](architecture.md). The app is for one owner on one laptop; the main assets are the Vast.ai key (money), the owner's voice and recordings (privacy), and the owner's disk.

## Assets and trust

| Asset | Who may see it | Where it lives |
|---|---|---|
| Vast.ai API key | The owner's session only | System keyring, else a `0600` file; never in logs, URLs, job files or rented machines |
| Recordings and voice models | The owner; the rented machine only during a job (REQ-015) | Data folder, mode `0700` |
| Episode text | The owner; the rented machine only for cloud rendering | Data folder |
| Instance key (per rental) | The job; the rented machine (its own instance only) | Job file, mode `0600` |
| Imported recordings (0.3.0) | The owner; the laptop only (transcript check runs locally) | Data folder, `recordings/<voice>/<lang>/imports/` |
| Results on the rented machine (0.3.0) | The owner; the rented machine only until the download window ends | No storage account; see [download window](architecture-cloud-storage.md) |

Trusted: the laptop OS account, the Python environment pinned by the app, the owner's Vast.ai account. Not trusted: any web page the owner opens in the same browser, the rented machine and its host, downloaded files until their hash is checked.

## Threats and controls

| Threat | Control |
|---|---|
| Web page or script in the browser calls the local API (CSRF) | All `POST`, `PUT`, `PATCH`, `DELETE` need an `Origin` equal to the server origin and the session token header; the token is generated at each start and given only to the served page |
| DNS rebinding (a remote site reaches the loopback server under its own name) | The `Host` header must be `127.0.0.1:<port>` or `localhost:<port>`; anything else is refused |
| Other users of the laptop | Loopback only; data folder `0700`; key file `0600`. A user with the same account can read the data: accepted residual risk |
| Key leakage through logs or errors | `secrets::Secret` has a redacting `Debug` and no `Display`; logs record IDs and counts only; errors from Vast.ai are passed through a filter that removes `Authorization` values |
| Key sent to the rented machine | Only the instance's own key is set in the start script; the Vast.ai key is never placed there |
| Command injection through host names, IDs or file names | No shell: `ssh` and `scp` get argument lists; host and port come from the API and are validated (host name or IP, port number); IDs are UUIDs |
| Path traversal | Paths are built from UUIDs only; import rejects absolute paths, `..`, links and devices, and checks size; extraction goes to a temporary folder first |
| Hostile or huge input text | Episode text limited to 1 MB and 5,000 turns (business limits: about 4-5 h of audio); parsers return errors, never panic; XML parser with no external entities or DTD |
| Oversized requests | Request body limit on every route (axum default lowered to 2 MB; recordings and imports use the file path routes with their own limit) |
| Unwanted rental or cost overrun | Quote with TTL bound to price and limits; spending ledger checked before a quote is accepted; run-time limit enforced locally and by the instance timer; destroy when the work ends and the download is checked, except a finished result still waiting: it is kept at most for the download window (preset 3 hours), then the machine destroys itself; worst case price x (run-time limit + window), reserved in the ledger; leftover scan at start-up |
| Rented machine keeps data | Owner's warning and consent (REQ-015); only the needed files are uploaded; destruction confirmed through the API; the host may keep copies (accepted, stated to the owner) |
| Malicious download (uv, model, package) | `uv` binary pinned by version and SHA-256; Python packages locked with hashes (`uv.lock`); model weights pinned to a Hugging Face revision and checked by SHA-256 when downloaded; trained checkpoints checked before use |
| Changed remote code | The start script is a fixed template; the image is pinned by digest; the vendored training scripts are in the repository |
| SSH host key substitution | Per-job known-hosts file with trust on first use; the key is read from the instance's SSH port information and recorded in the job file |
| Misuse of the voice (imitation) | Voices are local; backups are the owner's own exports; no sharing feature; consent record for any non-owner voice (REQ-038) |
| Disk filling up | Free space checked before install (35 GB, REQ-004) and before each job; a job stops with a clear message below 5 GB |
| Key stored inside the project or a repository (0.2.0) | The data folder is refused when a parent folder is a git project; `vast.key` and `*.key` are in `.gitignore`; a secret scan in the release gate refuses key-like strings in sources, docs, releases and archives |
| Key in a process list or a log (0.2.0) | No CLI is used; the key goes only in the `Authorization` header; the `ssh` key file is passed by path, never its content |
| Partial or corrupted download (0.2.0) | Resume by byte offset; SHA-256 checked per file against the remote `sha256sum`; three attempts, then the job fails with a message |
| Rented machine forgotten after the app is closed (0.2.0) | Catch-up at start-up; idle flag; the instance timer (REQ-013); the owner's choice to destroy is never bypassed |
| Estimated cost shown as a real bill (0.2.0) | Figures are labelled "estimate" until read from the Vast.ai billing endpoint; the endpoint is confirmed live before it is called "billed" |
| Oversized or hostile upload of a recording (0.3.0) | Body limit of 512 MiB per file on the upload route only; streamed to disk; type from magic bytes, never from the file name; stored under a UUID; a non-audio file is refused |
| Malicious media decoded in the app (0.3.0) | Pure-Rust decoder (`symphonia`, `mp3` feature only); decoding streams packet by packet and stops at 2 hours; truncated or garbage input is an error, never a panic; fuzzing is future work |
| Non-owner voice imported without consent (0.3.0) | The consent record of REQ-038 is required before the first import of another person's voice |
| Credential given to the rented machine (0.3.0) | Only the instance's own key, as before; no storage credential exists, so none reaches the machine |
| Result destroyed before the owner has it (0.3.0) | The machine is destroyed only after every file's SHA-256 matches the remote `sha256sum`; the window timer ends it at its time regardless (accepted cost of the design); the owner is warned 30 minutes before the end while the app runs and the start-up list shows expired results |
| Download cut by the window end (0.3.0) | The window is shown on the progress page and in the rental popup, with the file sizes; the owner chooses a longer window per job; the download resumes by byte offset if the owner starts it again in time |

## Secrets

- The key is entered once in Settings, stored with the keyring (service name `voice-podcast`), and shown only as "set" or "not set". The page never receives it back.
- If no keyring service is available (headless or minimal desktop), the key goes into `vast.key` in the data folder with mode `0600`. The app tells the owner which storage is used.
- 0.2.0: the data folder can be moved with `--data-dir`; the app refuses a data folder that lies inside a folder with a `.git` entry (any parent), so the key cannot be written into a project.
- 0.2.0: the key is not in any file the repository, the release snapshot or `sources.zip` includes.
- Tests use a fake keyring and a temporary folder; no real key is needed.
- 0.3.0: no second key exists (no storage account, see [download window](architecture-cloud-storage.md)).

## Cost safety (technical side of REQ-010..014)

- Quote first: `quote_id`, offer, price per hour, maximum hours, estimated total, expiry 10 minutes. A start with an expired or changed quote is refused.
- Limits from Settings (default 0.60 USD per hour, 6 hours, 6 USD per job; assumptions until the owner changes them). Offers above the price limit are not listed.
- Spending: each job reserves `price x maximum hours` before it starts; the reservation is replaced by the real amount at the end. A new rental is refused when the spending limit would be exceeded.
- Destroy: on error, cancel, on the local time limit (unfinished job only) and after the last SHA-256 check of a downloaded result; a finished result not yet downloaded keeps the machine for the download window only; then the list of instances is read until the instance is absent. If destroy fails, the app retries and keeps the instance on the start-up list.
- Quote: shows the price per hour, the maximum run time, the download window (preset 3 hours, 1 to 24 hours) and the worst-case total (run time + window) [TECHNICAL].
- Timer: the start script starts a loop that destroys the instance with its own key at the maximum run time if the result is not ready; once the result is ready it destroys the instance at the end of the download window, even past the maximum run time; if the live service does not allow it, the rental screen says so (REQ-013).

## Privacy

- Recordings, scripts and episode text stay on the laptop unless a cloud job is started. The consent of the owner for the upload is asked before the first rental (REQ-015).
- Logs hold no recording or episode text.
- 0.3.0: imported recordings and the transcript check stay on the laptop; no upload of imports to a rented machine.
- No telemetry, no accounts, no network calls except Vast.ai (owner's key), the one-time downloads (uv, Python packages, model weights) and nothing else. 0.3.0: no storage account; results stay on the rented machine until downloaded.

## Supply chain and licences

- `Cargo.lock` is committed. The licence allow-list for crates and Python packages: MIT, Apache-2.0, BSD, ISC, MPL-2.0, LGPL-3.0 (compatible with GPL-3.0), Zlib. Anything else (for example non-commercial model licences) is rejected.
- Model weights and their licence are checked on the model page before each new model is added (Qwen3-TTS Base and VoiceDesign: Apache-2.0 according to the upstream release; the weights page is to be checked again before the first download).
- 0.2.0: `cargo deny check` (licences and advisories) runs in the release gate; `cargo-deny` is MIT or Apache-2.0.
- 0.3.0: the audit flagged `zbus_names`, `zvariant` and `zvariant_derive` (unmaintained, RUSTSEC-2026-0371, 0370, 0372; no known vulnerability). They came from zbus 5 through `keepawake` and the zbus-based keyring store. Removed by the dependency change (ADR-046): no advisory is ignored. `cargo deny` checks each release target.
- 0.3.0: `symphonia` is MPL-2.0 (file-level copyleft, compatible with GPL-3.0).
- Pinned GitHub Actions versions are still a later change through the workflow.
