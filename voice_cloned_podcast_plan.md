# Voice-cloned podcast app: implementation plan

Written 2026-12-08, user interface revised 2026-12-11. Status: **plan only, nothing implemented**.

To resume, ask: "Implement `~/workspace/podcast_generator/voice_cloned_podcast_plan.md`, starting with phase 0."

Labels: **[checked]** read online on 2026-12-08, **[estimate]** my judgement, **[verify]** confirm before relying on it.

## 1. Goal

A local app with a user-friendly interface, built around a **huge text editor** for writing episodes:

1. Paste a Vast.ai API key.
2. Click **Train a voice model** **once**: record my voice in Italian and English in a popup (section 5, Recording), then rent a GPU, train, download the model, destroy the GPU.
3. Set up the actors (up to 5).
4. Write or paste the episode, click **Encode**, choose this laptop or Vast.ai, and get the audio later (hours, on the laptop).

Requirements:

- The interface is user friendly, and the text editor takes most of the window.
- The text can be written as plain text, YAML or XML (section 5, Text formats).
- The voice sounds natural, not robotic.
- **Train once, reuse for every episode.**
- Podcasts in **Italian and English**.
- Up to **5 actors**, each defined by a voice model file or by a description of the voice. Mine is the default.
- Up to 4-5 hours of generation per hour of audio is acceptable.
- Generation runs on this laptop by default; **rendering on a cloud GPU is available as a choice**.
- I want to **earn money** with the podcast, so every model must allow commercial use.
- Recording uses my professional mic and external audio card.

## 2. Feasibility

Possible, with two things unproven until phase 0 and phase 2:

| Question | What is known | Risk |
|---|---|---|
| Does it sound like me, and natural? | Fine-tuning on 30 minutes is a reasonable amount of data [estimate] | Only listening can tell |
| Is the laptop fast enough (5x real time or better)? | See section 4 | Real: no measurement on this machine |

### This machine

HP Pavilion 15-cs3xxx, Ubuntu 24.04, i7-1065G7 (4 cores, AVX-512), 15 GiB RAM, MX250 with 2 GB (not usable for this), 56 GB free on `/home`.

## 3. Model choice

| Model | Italian | Weights licence | Role |
|---|---|---|---|
| **Qwen3-TTS 1.7B Base** | yes [checked] | Apache-2.0 [checked] | First choice |
| Qwen3-TTS 0.6B Base | yes [checked] | Apache-2.0 [checked] | If 1.7B is too slow |
| Chatterbox Multilingual | [verify] | MIT [checked, secondary source] | Fallback |
| XTTS-v2 (`coqui-tts` fork) | yes | Coqui Public Model License, non-commercial [checked, secondary source] | Rejected: the podcast should earn money |
| Piper | yes | per voice [verify] | Rejected: not natural enough |

Official Qwen3-TTS fine-tuning [checked]:

- Single speaker, from the 1.7B or 0.6B Base model. Only 1.7B commands are shown, so 0.6B is [verify].
- Input is JSONL, one line per clip: `{"audio": "...", "text": "...", "ref_audio": "..."}`, same `ref_audio` on every line.
- `prepare_data.py` adds the audio codes, then `sft_12hz.py` trains and writes one checkpoint per epoch.
- Inference: `generate_custom_voice(text=..., speaker=<speaker_name>)`.
- The required sample rate is not stated [verify in the code].
- The README and the shell script give different batch size, learning rate and epochs, so these need tuning.

## 4. Speed on CPU

- Official docs show only CUDA and do not claim CPU support [checked].
- A third-party C runtime (`gabriele-mastrapasqua/qwen3-tts`) was measured by a blog on 4 vCPUs: 0.6B int8 at about 2.5-3.2x slower than real time [checked].
- The same blog lists 1.7B int8 at about 1.8-2.4x, without naming the hardware, so do not rely on it [checked].
- Whether that runtime loads **fine-tuned** checkpoints is unknown [verify]. This is the biggest technical risk.
- This laptop will throttle on long runs. Expect 3-10x with the lighter runtime, and possibly much worse with the official Python code [estimate].

If it is too slow, try in this order: the C runtime with int8; the 0.6B model; overnight runs; rendering on a cloud GPU (section 5).

## 5. Architecture

- **Rust** (`axum`): one program that serves a web page on `127.0.0.1` only, manages jobs, talks to Vast.ai and runs SSH.
- **Web page**: plain HTML and JavaScript embedded in the program. A desktop launcher opens it. The text editor uses CodeMirror (MIT [verify]), bundled in the program so that it works offline.
- **Python**: training on the GPU and inference on the laptop, in an environment the app installs (`uv`, pinned versions). Rust cannot replace this part.
- **Storage** in `~/.local/share/voice-podcast/`: recordings, models, jobs (JSON), episodes.
- **API key**: stored in the system keyring, or a `0600` file. Never logged and never sent to the rented machine.

### User interface

One main window. Everything else opens as a popup over it, so the text is never lost.

```
+------------------------------------------------------------+------------------+
| Actors:  [Andrea]  [Beatrice]  [Carlo]                     | ACTORS (3 of 5)  |
+------------------------------------------------------------+  Andrea    model |
| Title: ______________   Language: [Italian v]              |  Beatrice  descr.|
|                                                            |  Carlo     descr.|
|  Andrea: Good morning, Beatrice, how are you?              |  [+ Add actor]   |
|  Beatrice: All good, and you?                              |                  |
|                                                            | [Settings]       |
|                    MAIN TEXT EDITOR                        |                  |
|                                                            | [Train a voice   |
|                                                            |  model]          |
|                                                            |                  |
|                                                            |                  |
+------------------------------------------------------------+                  |
| Format: plain text (detected)   2 turns   about 4 s audio  | [Encode episode] |
+------------------------------------------------------------+------------------+
```

**Main text editor**

- Takes all the space not used by the actor bar, the status line and the narrow sidebar (about 80% of the width).
- Made for writing dialogue: large readable font, line numbers, one colour per actor, undo, find and replace.
- Detects the format (plain, YAML, XML) and shows it; I can override it.
- Underlines problems while I type (unknown actor, unclosed tag, empty turn) and says how to fix them.
- Saves automatically.

**Actor bar (top of the editor)**

- Shows the names of the configured actors, each in its colour, taken from the actor configuration.
- Clicking a name starts a new turn for that actor, written in the current format.

**Sidebar (right, small), from top to bottom**

1. **Actors**: add, rename or remove, **maximum 5**. Each has a name and **either** a voice model file **or** a description/prompt of how the voice should sound. A button plays a short preview. Model files can be exported as a backup.
2. **Settings** (popup): API key, Vast.ai credit, spending limit, dependency install, disk check, pronunciation list.
3. **Train a voice model**: opens the training popup.
4. **Encode episode** (at the very bottom): opens the encoding popup.

**Training popup**, one step at a time:

1. **Record**: name the voice; one sentence at a time; record, play, redo, next; level meter; minutes done; warnings for clipping, noise, silence; resume later.
2. **Send to Vast.ai**: offer and estimated cost, confirm button.
3. **Progress**: current step, progress bar, logs, cost so far, **Stop and destroy**.
4. **Listen and choose**: same test sentences, in both languages, from several checkpoints; pick the best, then assign it to an actor.

Closing the popup does not stop the training; the sidebar button shows the progress and reopens it.

**Encoding popup**

- **Encode on this laptop** (default) or **Send to Vast.ai**, each with estimated time and cost.
- Then progress and queue, preview, redo one line, download MP3 or WAV.
- It can be closed while the job runs, like the training popup.

### Text formats

All three are read into the same list of turns (actor, text).

**Plain text**: the actor's name at the beginning of a line, followed by `:`.

```
Andrea: Good morning, Beatrice, how are you?
Beatrice: All good, and you?
```

**YAML**: the actor is a list item under `discussion`, with the text indented below.

```yaml
discussion:
    - Andrea
        Good morning, Beatrice, how are you?
    - Beatrice
        All good, and you?
```

Standard YAML would read the name and the text above as one string, so the app uses its own parser for this layout. It also accepts the standard form `- Andrea: Good morning`.

**XML**: the actor's name is the tag.

```xml
<discussion>
    <Andrea>Good morning, Beatrice, how are you?</Andrea>
    <Beatrice>All good, and you?</Beatrice>
</discussion>
```

Rules:

- Actor names start with a letter and contain only letters, digits, `-` and `_`, so that they work in all three formats. `discussion` is reserved, and so are names starting with `xml`.
- Names are matched ignoring case.
- In plain text, only a configured actor's name starts a turn; other lines continue the previous turn. A line that looks like an unknown name is underlined.
- Text before any name is read by the default actor.
- In YAML and XML, an unknown name is an error, and encoding waits until it is fixed.
- Renaming an actor offers to update the text.

### Recording

- Choose the external audio card as input, and which channel the mic is on; record mono at 48 kHz, then convert to the rate the model needs.
- Browser capture with echo cancellation, noise suppression and auto gain **off**; saved as lossless WAV. If the browser cannot handle the audio card properly, capture in Rust (`cpal`) instead.
- Set the gain on the audio card so that peaks stay around -12 to -6 dBFS.
- **Both languages:** aim for 30 minutes in Italian and 20-30 in English [estimate]. Both go into one training of one voice [verify that the training script handles the language per clip]. If one language suffers, train one voice per language.
- The app supplies the script, so every clip has its transcript. Sentences of 3-15 seconds with questions, exclamations, numbers, names and a conversational podcast tone.
- Script text must be original or public domain, with about a third more than needed to allow for rejected takes.
- Keep 5% of clips out of training for comparison.
- Same mic, gain, room and distance in every session.

### Train once, reuse

- A saved voice is a folder: model checkpoint, reference clip, settings, model and runtime versions.
- Every episode loads it from disk. Generating **never** starts a training; retraining happens only if I ask.
- Pin the versions so that an update cannot break an old voice.
- Export and import as one file, to back up on the external disk.
- Keep the recordings too, so that a better model can be trained later without recording again.

### Actors

Up to 5, saved in the configuration and reused between episodes. Each one is defined in one of two ways:

| Option | How | Notes |
|---|---|---|
| Voice model file | A voice trained in the training popup, or an imported one | A real person other than me needs to give written consent; each new voice costs one training |
| Description / prompt | Describe the voice, using Qwen3-TTS VoiceDesign (1.7B only [checked, secondary source]), keep one sample as its fixed reference | No real person involved; consistency between episodes is [verify] |

- A fine-tuned model holds one speaker, so each trained actor has its own model.
- Render all of one actor's lines, then the next actor's, so that only one model is in RAM; then assemble in script order.
- Matching loudness and pause between turns. Overlapping speech and interruptions are out of scope.

### Training job

1. Check clips locally.
2. Search Vast.ai offers: 24 GB VRAM (such as an RTX 3090 or 4090), verified datacentre host, price under the limit.
3. Show the price and wait for my click.
4. Create the instance with a pinned image and a one-off SSH key.
5. Upload clips, check transcripts with Whisper, report misreads.
6. Prepare data, train, render test sentences per checkpoint.
7. Download the checkpoints worth comparing and verify checksums.
8. Destroy the instance and confirm through the API that it is gone.

### Cost safety (mandatory)

- Maximum price per hour, maximum run time, and a spending limit.
- Destroy on success, error or cancel. Destroy, not stop: a stopped instance still bills for disk [checked].
- A timer **on the instance** destroys it even if the laptop sleeps or loses network, using the per-instance key [verify that Vast.ai provides this].
- On start-up the app lists leftover instances and offers to destroy them.
- Vast.ai is prepaid: add only a small credit and leave auto top-up off [verify].

### Vast.ai API [checked, confirm in the official reference]

- `Authorization: Bearer <key>`
- Search `GET /api/v0/bundles/`, create `PUT /api/v0/asks/{offer_id}/`, destroy `DELETE /api/v0/instances/{id}/`
- The docs use both `console.vast.ai` and `cloud.vast.ai` as the host [verify].
- Keys can be scoped: grant only instance read and write, plus whatever attaching an SSH key needs [verify].

### Generation job

1. Normalise the text (numbers, dates, acronyms) and apply my pronunciation list.
2. Split into sentences; keep paragraph breaks as longer pauses.
3. Generate sentence by sentence and save each one, so a crash or reboot resumes where it stopped.
4. Flag suspicious clips (wrong length, long silence) and retry with another seed.
5. Join, add pauses, normalise loudness to about -16 LUFS, export.
6. Block automatic sleep while running; notify when done.

### Rendering on a cloud GPU (optional)

- Chosen per episode in the encoding popup; **local is always the default** and the app never switches by itself.
- Show the estimated cost and time, and wait for my click.
- Upload the saved voices and the text, render, download the audio, destroy the instance. No training.
- Same cost safety rules as training.
- A smaller GPU than for training may do [verify]. A one-hour episode should cost well under $1-2 including setup [estimate].
- A local job that was interrupted can be finished in the cloud: only missing lines are rendered.
- The cloud uses the official code and the laptop may use the C runtime, so they can sound slightly different [verify]. Do not mix them in one episode without listening.

## 6. Phases

| Phase | Work | Done when | Costs money |
|---|---|---|---|
| 0. Local test | Record 1-2 minutes with my mic; clone without training in both languages; try an invented second voice; measure speed and RAM for 1.7B and 0.6B, official code and C runtime | I have heard samples and seen real speed figures | No |
| 1. Editor and recorder | Rust server, main window (editor, actor bar, sidebar), three text formats, Settings popup, recording step of the training popup, Italian and English scripts | The same dialogue is read correctly in all three formats; both sets recorded | No |
| 2. Training | Vast.ai client, safety limits, training scripts, the rest of the training popup, model files and backup | A saved voice that runs on the laptop; no instance left | Yes |
| 3. Encoding | Encoding popup (local), several actors, voices from a description, queue, resume, export | A 10-minute episode with a trained and a described voice survives an interruption and completes, in each language | No |
| 4. Cloud encoding | The Send to Vast.ai choice | The same episode renders in the cloud; no instance left | Yes |
| 5. Polish | Pronunciation list per language, redo a line, usability pass, install script, README | Usable without a terminal | No |

**Stop points:** after phase 0 and phase 2, I decide whether quality and speed are good enough to continue.

In phase 2, first run a short training on a few clips to prove the whole chain, including loading the result on the laptop, before the full run.

### Tests

- Unit tests for the three text formats (including broken input and unknown actors), the 5-actor limit, text splitting, audio checks, job resume and cost limits.
- A fake Vast.ai server so that tests never rent anything.
- One real, cheap create-and-destroy test, only with my approval.

## 7. Cost and time [estimate, check current prices]

| Item | Estimate |
|---|---|
| One training run | 1-3 GPU hours, about $1-5 |
| First setup including failed attempts | $10-20 |
| Each episode, local | $0 (electricity only) |
| Each episode, cloud | Under $1-2 |
| Recording | 2-3 hours of my time for 50-60 usable minutes |
| Disk | 20-35 GB |

## 8. Privacy and use

- My recordings (and, for cloud rendering, my voice model) go to a machine run by a third party on Vast.ai and are removed when it is destroyed. Destruction does not guarantee the host kept no copy.
- The model can imitate me: keep it and its backups private.
- Only my voice, invented voices, or people who gave written consent.
- Before earning money: check the licence of every model and library actually shipped, and the AI-voice disclosure rules of each podcast platform and of the EU AI Act [verify]. Plan to say in each episode or its notes that the voices are AI-generated.

## 9. Decisions

| Question | Answer |
|---|---|
| Language | Italian and English |
| Earn money | Preferably yes: commercial-use licences only |
| Mic | Professional mic with an external audio card |
| Actors | Up to 5, each from a model file or a description |
| Text formats | Plain text (`Name:`), YAML, XML |
| Interface | One window: large editor, actor names on top, small sidebar on the right |
| Project folder | `~/workspace/podcast_generator` |

## 10. Sources

- <https://github.com/QwenLM/Qwen3-TTS> and its `finetuning/` folder
- <https://ocdevel.com/blog/20260711-quantized-cpu-tts>
- <https://docs.vast.ai/api-reference>
- <https://docs.vast.ai/api-reference/creating-instances-with-api>
- <https://github.com/idiap/coqui-ai-TTS>
