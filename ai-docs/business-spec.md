# Business spec (AI-only detail, source: the 0.1.0 plan)

Source plan written 2026-12-08, UI revised 2026-12-11, deleted after implementation. Everything needed from it is here. Labels from the plan: [checked] read online 2026-12-08, [estimate] judgement, [verify] confirm before relying on it.

## Stack stated by the plan (architect decides the details)
- Rust program with `axum`: serves the page on 127.0.0.1 only, manages jobs, talks to Vast.ai, runs SSH.
- Web page: plain HTML + JS embedded in the binary; CodeMirror (MIT [verify]) bundled, works offline. Desktop launcher opens the page.
- Python for training (GPU) and inference (laptop), in an environment the app installs with `uv`, pinned versions. Rust cannot replace this part.
- Recording: browser capture with echo cancellation, noise suppression, AGC off, lossless WAV; if the browser cannot handle the card, capture in Rust (`cpal`). Record mono 48 kHz, convert to the model rate (rate not stated by Qwen docs [verify]).
- Whisper used to check transcripts on the rented GPU.
- Storage: `~/.local/share/voice-podcast/` with recordings, models, jobs (JSON), episodes.
- API key: system keyring or a 0600 file; never logged, never sent to the rented machine.
- Project folder: `~/workspace/podcast_generator`.

## Models
| Model | Italian | Weights licence | Role |
|---|---|---|---|
| Qwen3-TTS 1.7B Base | yes [checked] | Apache-2.0 [checked] | first choice |
| Qwen3-TTS 0.6B Base | yes [checked] | Apache-2.0 [checked] | if 1.7B too slow; 0.6B fine-tuning commands [verify] |
| Chatterbox Multilingual | [verify] | MIT [checked, secondary] | fallback, NOT in 0.1.0 |
| XTTS-v2 (coqui-tts fork) | yes | Coqui Public Model License, non-commercial | rejected |
| Piper | yes | per voice [verify] | rejected, not natural enough |

Qwen3-TTS fine-tuning [checked]: single speaker, from 1.7B or 0.6B Base. Input JSONL, one line per clip: `{"audio": "...", "text": "...", "ref_audio": "..."}`, same `ref_audio` on every line. `prepare_data.py` adds audio codes; `sft_12hz.py` trains, one checkpoint per epoch. Inference: `generate_custom_voice(text=..., speaker=<speaker_name>)`. README and shell script give different batch size, learning rate and epochs: tune. Open: is training language per clip handled in one voice [verify]. VoiceDesign (1.7B only) [checked, secondary]; consistency between episodes [verify].

## Speed (CPU)
- Official docs: CUDA only, no CPU claim [checked].
- Third-party C runtime `gabriele-mastrapasqua/qwen3-tts` (source: https://ocdevel.com/blog/20260711-quantized-cpu-tts): 0.6B int8 about 2.5-3.2x slower than real time on 4 vCPU [checked]; 1.7B int8 about 1.8-2.4x, hardware unnamed (do not rely) [checked].
- Unknown [verify]: whether the C runtime loads fine-tuned checkpoints (biggest technical risk). Its licence is not stated in the plan: must be checked for commercial use before shipping (open question for architect).
- Laptop throttles on long runs; expect 3-10x with the light runtime, maybe worse with official Python [estimate].
- Fallback order if too slow: C runtime int8; 0.6B; overnight runs; cloud rendering.
- Product target (REQ-007): at most 5 h processing per audio hour (the goal line "4-5 hours per hour of audio is acceptable"; section 2's "5x real time or better" read as the same bound).

## Recording details
- Target 30 min Italian + 20-30 min English [estimate]; one voice; per-language fallback = one voice per language.
- Clips 3-15 s; script original or public domain, about one third more than needed; 5% held out.
- Same mic, gain, room, distance in every session. Peaks -12 to -6 dBFS.
- App supplies the script, so every clip has a transcript.

## Training job (steps, as in REQ-026..029)
1 check clips locally; 2 search offers: 24 GB VRAM (RTX 3090/4090 class), verified datacentre host, price under limit; 3 show price, wait for click; 4 create instance with pinned image and one-off SSH key; 5 upload clips, Whisper check, report misreads; 6 prepare data, train, render test sentences per checkpoint; 7 download checkpoints worth comparing, verify checksums; 8 destroy instance, confirm via API it is gone.
- A short trial run on a few clips first (REQ-037).

## Vast.ai API [checked, confirm in the reference]
- Auth `Authorization: Bearer <key>`. Search `GET /api/v0/bundles/`; create `PUT /api/v0/asks/{offer_id}/`; destroy `DELETE /api/v0/instances/{id}/`.
- Host name: `console.vast.ai` and `cloud.vast.ai` both appear [verify].
- Scoped keys: grant instance read/write plus SSH key attach [verify].
- Per-instance key for the on-instance timer; does Vast provide it [verify] (REQ-013).
- Destroy, never stop: a stopped instance still bills for disk [checked].
- Prepaid, small credit, auto top-up off [verify].
- Docs: https://docs.vast.ai/api-reference ; https://docs.vast.ai/api-reference/creating-instances-with-api

## Cost limits and defaults (assumption, editable)
Max price 0.60 USD/h; max run time 6 h; spending limit 5 USD per job. Plan gave no numbers; these are the PM's defaults (MINOR).

## Editor/formats details (REQ-040..051)
- Plain: `Name: text`. YAML layout: `discussion:` then `    - Andrea` and the text indented below (the app's own parser); standard `- Andrea: text` accepted. XML: `<discussion><Andrea>text</Andrea>...</discussion>`.
- Unknown-actor underline in plain text; in YAML/XML an error that blocks encoding.
- Renaming offers text update (REQ-063).

## Generation pipeline (REQ-071..077)
normalise (numbers, dates, acronyms) + pronunciation list -> split sentences, paragraph = longer pause -> generate and save each sentence (resume) -> flag bad clips (length, long silence), retry with another seed -> per actor (one model in RAM), then assemble in script order -> join, pauses, loudness about -16 LUFS, export MP3/WAV -> block sleep, notify.

## Cloud rendering (REQ-080..084)
Per episode, local default, never automatic. Show cost/time, wait for click. Upload saved voices + text, render, download, destroy. No training. Same cost rules. A one-hour episode "well under 1-2 USD incl. setup" [estimate]. Smaller GPU than training may do [verify]. Local C runtime vs official cloud code may sound different [verify]: do not mix without listening (REQ-083).

## Privacy and use (plan section 8)
Recordings (and for cloud, the voice model) go to a third-party host; removed on destroy, but host copy not guaranteed. The model can imitate the owner. Only owner's voice, invented voices, or written consent. Before earning money: check licence of every shipped model and library, and AI-voice disclosure rules of platforms and EU AI Act [verify]. Disclosure note in each episode (REQ-079).

## Phases and tests (plan section 6)
Phases 0-5 as in docs/business.md. Stop points after phases 0 and 2 are replaced for 0.1.0 by owner acceptance after release (decision in business.md).
Tests required by the plan: unit tests for the three formats (broken input, unknown actors), the 5-actor limit, text splitting, audio checks, job resume, cost limits; a fake Vast.ai server so tests never rent; one real cheap create-and-destroy test only with the owner's approval (not in the automated gate, not in CI).

## Cost and time estimates [estimate]
Training run 1-3 GPU h, about 1-5 USD; first setup incl. failed attempts 10-20 USD; local episode 0 USD (electricity); cloud episode under 1-2 USD; recording 2-3 h for 50-60 usable minutes; disk 20-35 GB.

## Sources (plan section 10)
https://github.com/QwenLM/Qwen3-TTS (finetuning/); https://ocdevel.com/blog/20260711-quantized-cpu-tts; https://docs.vast.ai/api-reference; https://docs.vast.ai/api-reference/creating-instances-with-api; https://github.com/idiap/coqui-ai-TTS.

## Open [verify] items for the architect and engineer
C runtime licence and fine-tuned loading; Qwen sample rate; per-clip language in one training; Qwen 0.6B fine-tune; Vast host name, scoped keys, on-instance timer, prepaid rules; CodeMirror licence; VoiceDesign consistency; smaller GPU for cloud rendering.
