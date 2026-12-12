# Take cleaning: design (0.6.0, planned)

Every take (recorded or imported) is cleaned and levelled before training, with filters only: no machine-learning model. The raw take is never changed. Business rules: REQ-135 to REQ-137 (docs/business-voices.md).

## What the cleaning does

In this order, with one set of constants in `audio::clean` (tuned by listening, see the risk on artefacts):

1. **Rumble removal**: a second-order high-pass at 80 Hz.
2. **Hiss and hum reduction**: a spectral gate. The noise profile is learnt from the quietest parts of the take (the 2000 quietest frames). Parts close to that profile are lowered to a floor of -12 dB, not removed, so the voice keeps its air. Steady hum is a steady bin and is handled by the same gate.
3. **Silence trim**: silence below -45 dBFS is removed at both ends, keeping 150 ms.
4. **Level**: gain so that the peak lands at -2 dBFS (the window is -3 to -1 dBFS). The gain is at most +30 dB.

## Files

- The raw take stays as it was recorded or imported (`<take>.wav`).
- The cleaned copy is `<take>.clean.wav` in the same folder: 48 kHz, mono, 24-bit.
- The take record keeps a `clean` entry: file, version (1), report, peaks before and after, gain, trimmed start and end. Takes saved before 0.6.0 have no entry and are not cleaned.
- Training uses the cleaned copy when it exists; the clip checks (length 3 to 15 s, levels) are made on the file that will be uploaded.
- The switch **Clean takes** in Settings (default on) controls new takes only. With it off no copy is made.

## Reports

| Report | When | What happens |
|---|---|---|
| OK | normal take | Copy made, used for training |
| Silent | peak below -40 dBFS | No copy; the raw take is kept and listed as silent |
| Clipped | a sample at full scale in the raw take | Copy made and used; listed as clipped (not repaired) |
| Too quiet | gain needed above +30 dB | Copy made at +30 dB; listed as too quiet |
| No pause | no quiet part to learn the noise from | Gate skipped; copy made; listed |

The recording step shows the report of each take with its reason. Before a rental, the problem takes are listed with the other local checks (REQ-010). A take is never deleted or replaced by the app because of a report; the owner decides whether to record it again.

## How it runs

- A job of kind `Clean` (jobs runner, one at a time) starts when a take is saved, or when an import has been copied. Recording is never delayed: the job reads the saved file, not the live writer.
- Three streaming passes: measure; gate, trim and write a 24-bit intermediate; apply the gain and write the final copy through a temporary name and an atomic rename. Memory stays below about 64 MB whatever the take length [estimate].
- Before it starts, free disk must be at least the raw size plus 5 GB; otherwise the job stops with "not enough disk" and leaves no partial file.
- Speed target: at most 0.1 times the take's length on the laptop (a 2 h take within 12 min) [estimate, measured by the owner].

## Consequences

- Each take has up to one extra copy of about the same size (about 0.5 GB per hour of take). Storage notes show the total.
- Filters can colour the voice. The fallback is the switch; the constants are one place to change.
- Only 48 kHz mono input is accepted; imports already convert to it.
