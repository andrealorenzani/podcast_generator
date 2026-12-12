# Non-functional requirements and test strategy

Back to the [architecture overview](architecture.md).

## Targets

| Area | Target | Source |
|---|---|---|
| Local generation speed | At most 5 hours of processing per hour of audio on the owner's laptop; the speed check reports the measured ratio | REQ-007, REQ-005 |
| Planning estimate for speed | 3-10x expected with the official code on CPU is a risk, not a promise [estimate] | business plan section 4 |
| Memory during local generation | One model in memory at a time; peak memory of the worker shown by the speed check; planning budget up to 10 GB of 15 GiB [estimate] | REQ-075, REQ-005 |
| Disk | Free space of at least 35 GB before install; 20-35 GB used by the app and models [estimate] | REQ-004 |
| Window start | First window on screen under 2 s on the owner's laptop [estimate]; no port opened | REQ-001 |
| Editor responsiveness | Keystroke to paint under 16 ms with 1,000 turns (measured by the owner, not in CI); parse of 1,000 turns under 50 ms; text saved within 1 s after typing stops | REQ-041 |
| Window memory (0.4.0) | At most 150 MB resident above the job memory [estimate] | design target |
| Idle and repaint (0.4.0) | No repaint without input or a running job; a running job repaints at most once per second; recording meter 20 times per second | REQ-021 |
| Recording | No dropped samples: a ring buffer of at least 1 s between the audio callback and the disk writer; the level meter updates at least 10 times per second | REQ-020, REQ-021 |
| Reliability | Crash, reboot or network loss never loses a finished clip; a job resumes from its manifest; destroy is retried until the instance is gone | REQ-012, REQ-073 |
| Cost | Never more than the spending limit by design; the fake-server tests prove the refusals | REQ-011 |
| Clip checks | Clips of 3-15 s; peaks around -12 to -6 dBFS (guidance) | REQ-022, REQ-024 |
| Loudness | About -16 LUFS for the joined episode | REQ-076 |
| Overlap assembly | One hour of episode mixed in under 30 s on the laptop; one clip plus the output buffer in memory [estimate] | REQ-096, REQ-097 |
| Import | 512 MiB per file; MP3 decode of one hour at 128 kbps under 60 s; streamed, no whole-file copy in memory [estimate] | REQ-099 |
| Transcript match of imports | Under 1 min of CPU per 10 min of imported audio [verify] | REQ-100 |
| Results on the rented machine | 100% of downloaded files checked by SHA-256 before the machine is destroyed; the deadline destroys the machine at the window end, with the window in the quote | REQ-102..106 |

Speed is measured on the owner's laptop only. Tests check the ratio arithmetic and the threshold logic, not the real speed (acceptance by the owner, see business decision D16).

### 0.6.0 targets (planned, [estimate] unless measured)

- Cleaning at most 0.1 times the take length on the laptop; peak memory at most 64 MB whatever the length; free disk at least the raw size plus 5 GB before cleaning.
- Train a voice model click returns in under 50 ms with a slow fake provider; at least 5 s between searches of one provider; repaint only when a slot changes.

## Portability

- Tested platform: Ubuntu 24.04 on the owner's laptop (x86-64). The window needs OpenGL 3 or OpenGL ES 3 (`glow` backend); a machine without it is told so at start-up [TECHNICAL message].
- Linux-only parts: the keyring backend and the sleep inhibition through D-Bus (`dbus`), the launcher entry, and the X11 or Wayland window system. macOS and Windows keep their own keyring and sleep helpers; their launchers (the application bundle and the shortcut) are built by CI and checked only by script (R-S34).
- Release builds for Linux, macOS and Windows are produced by CI (`.github/workflows/build.yml`). macOS and Windows are not tested by the owner; the README says so. The macOS bundle and the Windows shortcut are unsigned (0.4.0).
- Build dependencies on Linux: ALSA headers (`libasound2-dev`), libdbus (`libdbus-1-dev`), and for the window the X11, Wayland, xkbcommon and OpenGL development packages (exact list in the CI workflow, R-S28).
- File permissions `0600`/`0700` are applied on Unix; on Windows the data folder is created in the user profile and the permission step is skipped (stated in the README).

## Maintainability

- Library crate `podcast_generator` with the modules listed in [components](architecture-components.md); `src/main.rs` only wires it (coverage rule).
- Layers: `ui` (screens) calls `app` (services) which calls the domain modules; the domain modules do not know the window.
- Every external system behind a trait: `TtsEngine` (laptop worker), `GpuProvider` (one per provider, with its capability table), `RemoteShell` (ssh/scp), `Capture` (audio input), `Keyring`, `Clock`. Tests use fakes.
- Rust edition 2024; `rustfmt` and `clippy -D warnings` must pass.

## Test strategy

- Unit tests per module, annotated `// covers: REQ-NNN` where a requirement is implemented.
- Window (0.4.0): screens tested headless with `egui_kittest` (no display, no GPU needed): each screen is driven through its widgets and its service calls; the same action gives the same result as before the port (REQ-107).
- Parsers: the same dialogue in three formats gives the same turns (REQ-046); broken input (unclosed tag, bad indentation, unknown actor, empty turn, invalid UTF-8 names, very long lines) gives diagnostics and never panics.
- Script document (0.4.0): writing at voice creation, headings give style and instruction, an edit made in another application is read back, an unknown style is listed as an error, a file is not overwritten without confirmation, the open action uses a UUID path only.
- Actors: the sixth actor is refused; names rules (REQ-051); rename plan (REQ-063).
- Text: normalisation for numbers, dates and acronyms in Italian and English; sentence split; abbreviations.
- Audio: clip checks on generated signals (silence, clipping, long clip, short clip, noise floor); loudness of a known signal; join with pauses keeps script order; overlap timeline (start at the middle of the previous turn, -6 dB while both play, 20 ms interrupt fade, never clipped); MP3 generated in the test decodes to the master; truncated MP3 is an error; long file cut at pauses within 3-15 s.
- Jobs: resume after a simulated crash at each clip; interrupted job marking; one job per kind; repaint requested on progress.
- Cost: quote expiry, changed quote, limit refusals, spending ledger, reservation release, window in the worst case.
- Providers: one fake HTTP server per provider (a small `std::net` helper in `testkit`, no network) implements the endpoints used: Vast.ai (offers, create, list with labels, destroy, charges), RunPod (catalog, create, get, delete, billing), GPU.ai (pricing, create, get, delete, usage, account keys), Packet.ai (launch options, create, connection, list, delete). Tests cover destroy retry, destroy-on-error paths, the kept machine after a failed download, leftover listing, the refusal to create without a confirmed quote, the request shape (no provider key in the body, env or start script), and the capability refusals (REQ-112).
- Takes survive a simulated crash (no finalise) with the length repaired; readiness per style and language; download cut and resumed at the byte offset; checksum mismatch retried then failed; catch-up with a running, a finished and an orphan instance (the orphan is never destroyed without confirmation); idle after 15 minutes without a status change (fake clock); quote refused after its TTL; the key refused inside a git project.
- Training and cloud: the `RemoteShell` fake returns scripted status files; checksum mismatch stops the job; the trial-run gate (REQ-037) is enforced.
- Engine: `FakeEngine` produces tones with known length; the process protocol is tested with a stub worker that answers JSON lines.
- Download window (REQ-102..106): machine destroyed right after a verified download, kept when a check fails, destroyed by the deadline at its end (fake server).
- Security: no listener is opened at start-up; redaction of the key in `Debug` and in error text; path traversal and link refusals on import; import size and type refusals; the secret scan with the four key formats.
- No test rents a machine, downloads a model or calls a real provider. A live create-and-destroy check is not part of the suite; it is a manual procedure for the owner with approval (REQ-010, REQ-115).

## Coverage

- Line coverage at least 85% (`scripts/coverage.sh --fail-under 85`), `src/main.rs` excluded.
- Feature coverage 100%: each implemented REQ has a test with `// covers:`.
- Requirements that only the owner can check (natural voice, correct reading, real laptop speed, real rental, the editor speed on the laptop) are acceptance steps, not tests (business decision D16).

## MSRV

- The project follows the latest stable Rust (owner's request, 0.2.0). At release, `rust-version` in `Cargo.toml` is set to the stable toolchain that runs the release gate (1.100 in `Cargo.toml` for 0.4.0), so an older toolchain fails clearly. Crates with a lower minimum do not raise the value; the window toolkit needs 1.95.
- Before each release: `rustup update stable`, `cargo update`, then the full gate; a failing update is fixed or pinned in `Cargo.lock` with a note.
