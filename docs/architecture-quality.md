# Non-functional requirements and test strategy

Back to the [architecture overview](architecture.md).

## Targets

| Area | Target | Source |
|---|---|---|
| Local generation speed | At most 5 hours of processing per hour of audio on the owner's laptop; the speed check reports the measured ratio | REQ-007, REQ-005 |
| Planning estimate for speed | 3-10x expected with the official code on CPU is a risk, not a promise [estimate] | business plan section 4 |
| Memory during local generation | One model in memory at a time; peak memory of the worker shown by the speed check; planning budget up to 10 GB of 15 GiB [estimate] | REQ-075, REQ-005 |
| Disk | Free space of at least 35 GB before install; 20-35 GB used by the app and models [estimate] | REQ-004 |
| Editor responsiveness | Parse of a 1,000-turn text under 50 ms; text saved within 1 s after typing stops | REQ-041 |
| API latency | Any call except job start under 200 ms | design target |
| Recording | No dropped samples: a ring buffer of at least 1 s between the audio callback and the disk writer; the level meter updates at least 10 times per second | REQ-020, REQ-021 |
| Reliability | Crash, reboot or network loss never loses a finished clip; a job resumes from its manifest; destroy is retried until the instance is gone | REQ-012, REQ-073 |
| Cost | Never more than the spending limit by design; the fake-server tests prove the refusals | REQ-011 |
| Clip checks | Clips of 3-15 s; peaks around -12 to -6 dBFS (guidance) | REQ-022, REQ-024 |
| Loudness | About -16 LUFS for the joined episode | REQ-076 |
| Overlap assembly (0.3.0) | One hour of episode mixed in under 30 s on the laptop; one clip plus the output buffer in memory [estimate] | REQ-096, REQ-097 |
| Import (0.3.0) | 512 MiB per file; MP3 decode of one hour at 128 kbps under 60 s; streamed, no whole-file copy in memory [estimate] | REQ-099 |
| Transcript match of imports (0.3.0) | Under 1 min of CPU per 10 min of imported audio [verify] | REQ-100 |
| Results on the rented machine (0.3.0) | 100% of downloaded files checked by SHA-256 before the machine is destroyed; the window timer destroys the machine at its end, with the download window in the quote | REQ-102..106 |

Speed is measured on the owner's laptop only. Tests check the ratio arithmetic and the threshold logic, not the real speed (acceptance by the owner, see business decision D16).

## Portability

- Tested platform: Ubuntu 24.04 on the owner's laptop (x86-64). The code avoids Linux-only APIs in the core; Linux-only parts are the keyring backend and the sleep inhibition, both through the D-Bus session bus (`dbus`, from 0.3.0; macOS and Windows keep `keepawake`), and the `ssh` binary used from `PATH`.
- Release builds for Linux, macOS and Windows are produced by CI (`.github/workflows/build.yml`). They are not tested by the owner in 0.1.0; the README says so.
- Build dependency on Linux: ALSA development headers for `cpal` (`libasound2-dev`) and, from 0.3.0, libdbus development files (`libdbus-1-dev`); to be listed in the README install notes.
- File permissions `0600`/`0700` are applied on Unix; on Windows the data folder is created in the user profile and the permission step is skipped (stated in the README).

## Maintainability

- Library crate `podcast_generator` with the modules listed in [components](architecture-components.md); `src/main.rs` only wires it (coverage rule).
- Every external system behind a trait: `TtsEngine` (laptop worker), `CloudApi` (Vast.ai), `RemoteShell` (ssh/scp), `Capture` (audio input), `Keyring`, `Clock`. Tests use fakes.
- Rust edition 2024; `rustfmt` and `clippy -D warnings` must pass.

## Test strategy

- Unit tests per module, annotated `// covers: REQ-NNN` where a requirement is implemented.
- Parsers: the same dialogue in three formats gives the same turns (REQ-046); broken input (unclosed tag, bad indentation, unknown actor, empty turn, invalid UTF-8 names, very long lines) gives diagnostics and never panics.
- Actors: the sixth actor is refused; names rules (REQ-051); rename plan (REQ-063).
- Text: normalisation for numbers, dates and acronyms in Italian and English; sentence split; abbreviations.
- Audio: clip checks on generated signals (silence, clipping, long clip, short clip, noise floor); loudness of a known signal; join with pauses keeps script order.
- Jobs: resume after a simulated crash at each clip; interrupted job marking; one job per kind.
- Cost: quote expiry, changed quote, limit refusals, spending ledger, reservation release.
- Vast.ai client: a fake HTTP server implements the endpoints used (offers, create, list with labels, destroy, charges); tests cover destroy retry, destroy-on-error paths and the kept machine after a failed download, leftover listing and the refusal to create without a confirmed quote. The fake server never leaves the machine.
- 0.2.0: takes survive a simulated crash (no finalise) with the length repaired; readiness per style and language; download cut and resumed at the byte offset; checksum mismatch retried then failed; catch-up with a running, a finished and an orphan instance (the orphan is never destroyed without confirmation); idle after 15 minutes without a status change (fake clock); quote refused after its TTL; the key refused inside a git project.
- Training and cloud: the `RemoteShell` fake returns scripted status files; checksum mismatch stops the job; the trial-run gate (REQ-037) is enforced.
- Engine: `FakeEngine` produces tones with known length; the process protocol is tested with a stub worker that answers JSON lines.
- 0.3.0 (built): overlap timeline (start at the middle of the previous turn, -6 dB while both play, 20 ms interrupt fade, never clipped); marks in the three formats give the same turns; MP3 generated in the test by `mp3lame-encoder` decodes to the master; truncated MP3 is an error; long file cut at pauses within 3-15 s; transcript match with a fake transcriber; missing list counts imports; sleep inhibit falls back when the bus is missing; download window (REQ-102..106): machine destroyed right after a verified download, kept when a check fails, destroyed by the window timer at its end (fake server), worst-case cost includes the window.
- No test rents a machine, downloads a model or calls the real Vast.ai service. A live create-and-destroy check is not part of the suite; it is a manual procedure for the owner with approval (REQ-010 and plan section 6).
- Security tests: `Host` and `Origin` refusals, missing token refusal, path traversal and link refusals on import, redaction of the key in `Debug` and in error text.

## Coverage

- Line coverage at least 85% (`scripts/coverage.sh --fail-under 85`), `src/main.rs` excluded.
- Feature coverage 100%: each implemented REQ has a test with `// covers:`.
- Requirements that only the owner can check (natural voice, correct reading, real laptop speed, real rental) are acceptance steps, not tests (business decision D16).

## MSRV

- The project follows the latest stable Rust (owner's request, 0.2.0). At release, `rust-version` in `Cargo.toml` is set to the stable toolchain that runs the release gate (1.100 expected for 0.2.0, to be re-checked with `rustup` on that day), so an older toolchain fails clearly. Crates with a lower minimum do not raise the value.
- Before each release: `rustup update stable`, `cargo update`, then the full gate; a failing update is fixed or pinned in `Cargo.lock` with a note.
