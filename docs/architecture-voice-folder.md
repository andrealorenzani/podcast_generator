# Voice folder, emotion tags and guides (0.6.1, planned)

Back to the [architecture overview](architecture.md). Covers REQ-143 to REQ-148: the portable voice folder, its owner-only storage, the emotion tags and how a tagged turn is rendered, and the guides.

## Portable voice folder (REQ-146)

After a download passes its SHA-256 check, the voice folder `voices/<voice-id>/` in the data folder holds:

```
checkpoint/                       model files (as before)
reference.wav                     default reference clip (as before)
references/<lang>/<style>.wav     one reference clip per language and emotional style (0.6.1)
references.json                   style, language, transcript, duration and source take of each clip (0.6.1)
voice.json                        settings, speaker name, base model and revision, runtime versions, consent, files with SHA-256
how-to-load.txt                   plain text note: what the files are and how to load them outside the app (0.6.1)
script.md                         the voice's script (as before)
```

- The folder does not depend on `config.json`, `ledger.json` or any database: everything needed is in the folder. Paths inside it are relative.
- `voice.json` lists every file of the folder (path, size, SHA-256). The one-file export (Saved voices, one uncompressed tar) is built from this list only, and import checks the same list. The folder and the export therefore hold the same content.
- `how-to-load.txt` is written by the app at install time: base model and revision, speaker name, the pinned runtime versions, how to load the checkpoint with the pinned package, and a line that the voice is private and needs the owner's consent.

## Owner-only storage (REQ-147)

- On Unix, after install and after import, the folder is set to mode `0700` and every file in it to `0600` (`store::set_mode`). If the mode step fails, the install stops and the staged folder is removed; an earlier voice is not touched.
- On Windows the permission step is skipped, as stated in the README and in [quality](architecture-quality.md).
- No encryption in 0.6.1 (D88, ADR-081). Anyone with the owner's account can read the folder.
- The model is never written to a log and never sent to a provider after the download, except for cloud rendering (REQ-039, unchanged).

## Emotion tags (REQ-143, REQ-144)

**Parsing.** The `text` module reads an optional tag `[<style>]` at the start of a turn, after the colon, and after an overlap or interruption mark (`[interrupt] [cheerful] ...`). The style is one of the eleven names of REQ-086, matched ignoring case. In XML it is the `emotion` attribute of the actor's tag. The result is `Turn.emotion: Option<Style>`. An unknown name is an error shown as in REQ-043; encoding waits. The format rewrite (REQ-134) keeps the tag.

**Generation.** `Line` gets `emotion: Option<String>`. A tagged line's clip key is the untagged key with `-<style>` appended; an untagged line keeps its key, so clips already rendered stay valid.

**Rendering.**
- Voice model actor: the engine receives, for the line, the reference pair `references/<lang>/<style>.wav` and its transcript from `references.json`, used exactly as the default reference is used today (voice cloning with reference audio and text). If the voice has no clip for that pair, the default `reference.wav` is used and the render log counts the fallback (no text is logged).
- Voice description actor: the instruction text is the description followed by `, ` and the style name, for example `calm, warm voice, cheerful`.

**Clip choice (at install).** For each style and language, the clip is the cleaned copy (REQ-136) of the take whose transcript exists and whose length is 3 to 10 seconds and is closest to 6 seconds (the earlier take on a tie). Clips are copied without resampling. If no take fits, the pair has no clip and falls back as above; the owner sees it in the training check's report, not as a block.

**Size (estimate).** About 1 MB per 7-second clip at 48 kHz, 24-bit mono; up to 22 clips (11 styles, 2 languages) make about 25 MB per voice. The folder is uploaded to a rented machine as a whole (REQ-089), so the cost of the upload grows by the same amount.

**Voices made before 0.6.1** have no `references/`: their tagged lines use the default reference and the render says so. Using the training takes for them is future work.

## Guides (REQ-141, REQ-142, REQ-145, REQ-148)

- `docs/script-guide.md`: the three text formats, the overlap, interruption and emotion marks, the YAML layout, the list of tags, each error with its fix, and the text-generation section (a prompt to copy and an example output). The example output is read by a test (`covers: REQ-145`), so the example stays valid.
- `docs/training-guide.md`: good training material and what can happen at each of the eight training steps (estimates marked as such).
- The README table of contents (REQ-141) is written by hand by the Documenter from the `##` headings; there is no generator.

## Risks

- R30: the effect of a tag on the voice is judged by listening. Fallback: keep the tags, use the default reference for every style (owner's decision).
- Reference clips and their transcripts must match; a clip cut mid-word would degrade the style. Only whole takes are used (see clip choice).
- The voice-description instruction with a style word is untested on the model; checked by listening.
