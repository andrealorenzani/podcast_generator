# Voices: recording, training and saved voices

The owner records his own voice once, in Italian and English. A voice model is trained on a rented GPU and then runs on the laptop for every episode. Training happens only when the owner asks for it.

## Recording

- The owner chooses the external audio card and the channel the microphone is on. Audio is recorded mono at 48 kHz, saved as lossless WAV, and converted later to the rate the model needs.
- Capture disables echo cancellation, noise suppression and automatic gain. Gain is set on the audio card so that peaks stay around -12 to -6 dBFS.
- The app gives one script sentence at a time. Each take can be recorded, played, redone or skipped to the next sentence. A level meter and minutes per language are shown; work can be resumed later.
- Warnings for clipping, noise and silence are shown on each take.
- Minimum material (estimate): about 30 minutes Italian and 20 minutes English, in one voice. Each take is capped at 60 seconds; the total length is not limited, and longer recordings are useful for training. If one language suffers, one voice per language is the fallback.
- Clips are 3-15 seconds long, each with the transcript of the script it reads. The script has questions, exclamations, numbers, names and a conversational podcast tone, and about one third more text than needed for rejected takes.
- Script texts shipped with the app are original or public domain.
- 5% of clips are kept out of training for comparison.
- Recordings are kept, so a better model can be trained later without recording again.
- Planned 0.2.0: each take is written to disk while it is recorded, so a crash loses at most the take in progress.
- Planned 0.2.0, emotion script: the script is split into emotional styles (neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing), each with its own sentences in Italian and English, original or public domain, at least 30 sentences per style and language, shipped with the app. The styles are training material; per-line emotion control is not in 0.2.0 (a later version may add it). The recording step shows the style of each sentence, the minutes per style and language, and what is still missing.
- Planned 0.2.0: before upload the app checks that every style and language has its minimum and that every clip has its transcript; it lists what is missing. Nothing is uploaded or rented until the check passes.

## Training

1. The app checks the clips locally and lists problems before anything is rented.
2. It searches Vast.ai offers with 24 GB of GPU memory on a verified datacentre host, under the price limit (see [business-cloud.md](business-cloud.md)).
3. The owner sees the price and confirms.
4. The instance is created from a pinned image with a one-off SSH key.
5. Clips are uploaded; transcripts are checked with a speech recogniser and misreads are reported.
6. Data is prepared, the model is trained (one checkpoint per epoch) and test sentences are rendered for each checkpoint.
7. The checkpoints worth comparing are downloaded and their checksums verified.
8. The instance is destroyed and its removal is confirmed.

The training popup has four steps: **Record**, **Send to Vast.ai**, **Progress** (current step, bar, logs, cost so far, **Stop and destroy**) and **Listen and choose**. Closing the popup does not stop training; the sidebar button shows progress and reopens it.

**Listen and choose:** the same test sentences in Italian and English are rendered from several checkpoints. The owner picks the best one and assigns it to an actor.

A short trial training on a few clips is offered first and the owner may skip it; it proves the whole chain, including loading the result on the laptop.

Planned 0.2.0, training questions: before any rental the popup asks the owner every choice the training needs, each with its default and its effect on time and cost: detail level (quick, standard, detailed, maximum; default standard), GPU model and memory (default 24 GB minimum), disk size, maximum price per hour, maximum run time, number of checkpoints to compare, languages to train, trial run first or not, and whether the machine is destroyed right after the download (default yes). Offers show GPU, GPU memory, system memory, disk, host reliability, location, price per hour and the estimated total, from the Vast.ai API or CLI. Nothing is rented before the owner confirms.

Planned 0.2.0, catch-up (training and cloud rendering): the state of a training job or a cloud render is saved on disk. If the app is closed, training goes on on the rented machine; at the next start the app reconnects, shows progress and cost, downloads the finished checkpoints after checksum checks, and lists every machine still active. A machine with no running job is flagged as idle and the owner is asked to destroy it. A machine whose results cannot be downloaded is kept, and keeps billing, until the owner retries the download or confirms destroying it, or until its run-time limit is reached; the app warns before the limit that unrecovered results will be lost with the machine (REQ-012).

## Saved voices

- A saved voice is a folder: model checkpoint, reference clip, settings, model and runtime versions. Versions are pinned, so an update cannot break an old voice.
- Every episode loads the voice from disk. Generation never starts a training.
- A voice can be exported and imported as one file, for backup on the external disk.
- Voice models are stored only on the owner's disk and in the backups he exports. They leave the laptop only for cloud rendering.
- A fine-tuned model holds one speaker, so each trained actor has its own model.

## Consent and privacy

- The model can imitate the owner: keep it and its backups private.
- A voice of a real person other than the owner is accepted only after the owner records a written-consent confirmation (person's name and date), stored with the voice. The app does not verify it.
- Only the owner's voice, invented voices, or people who gave written consent are used.

## Requirements

- REQ-020 (implemented): The recording step: the owner names the voice; one script sentence at a time; record, play, redo, next; level meter; minutes per language; resume later.
- REQ-021 (implemented): Recording uses the chosen external audio card and channel, mono 48 kHz lossless WAV, with echo cancellation, noise suppression and automatic gain off.
- REQ-022 (implemented): Each take is checked for clipping, noise and silence, and the owner is warned; gain guidance keeps peaks around -12 to -6 dBFS.
- REQ-023 (implemented): Minimum material: about 30 minutes Italian and 20 minutes English (estimate), with about one third more script than needed; each take is capped at 60 seconds and the total length is not limited; the progress per language and style is shown.
- REQ-024 (implemented): Clips are 3-15 seconds long and each has the transcript of the script it reads.
- REQ-025 (implemented): The script texts shipped with the app are original or public domain.
- REQ-026 (implemented): Clips are checked locally (length, clipping, silence, noise) and problems are listed before any rental.
- REQ-027 (implemented): Training runs on a rented GPU chosen by the owner from the offers (at least 24 GB of memory by default), on a verified datacentre host, under the price limit, from a pinned image with a one-off SSH key.
- REQ-028 (implemented): After upload the transcripts are checked with a speech recogniser and misreads are reported to the owner.
- REQ-029 (implemented): The training job prepares the data, trains with one checkpoint per epoch, renders the test sentences per checkpoint, downloads the checkpoints worth comparing and verifies their checksums.
- REQ-030 (implemented): 5% of the clips are held out of training for comparison.
- REQ-031 (implemented): The training popup shows the current step, progress bar, logs, cost so far and a Stop and destroy button; closing it does not stop training, and the sidebar reopens it.
- REQ-032 (implemented): Listen and choose: the same test sentences in Italian and English from several checkpoints; the owner picks one and assigns it to an actor.
- REQ-033 (implemented): Generation never starts a training; training runs only when the owner asks for it.
- REQ-034 (implemented): A saved voice is a folder with checkpoint, reference clip, settings, model and runtime versions; versions are pinned so that an update cannot break an old voice.
- REQ-035 (implemented): A voice can be exported and imported as one file for backup.
- REQ-036 (implemented): Recordings are kept after training, so a better model can be trained later without recording again.
- REQ-037 (implemented): A short trial training on a few clips is offered before a full run; it checks the whole chain, including loading the result on the laptop.
- REQ-038 (implemented): A voice of a real person other than the owner is accepted only with a recorded written-consent confirmation (name and date) stored with the voice.
- REQ-039 (implemented): Voice models are stored only on the owner's disk and in the backups he exports; they leave the laptop only for cloud rendering (REQ-081).
- REQ-085 (implemented): Each take is written to disk while it is being recorded, so an app or system crash loses at most the take in progress.
- REQ-086 (implemented): The training script is split into emotional styles (neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing), each with its own sentences in Italian and English (original or public domain), at least 30 sentences per style and language, shipped with the app; the recording step shows the style of each sentence and the minutes per style and language. The styles are training material only: 0.2.0 has no emotion control in the editor.
- REQ-087 (implemented): Each take is capped at 60 seconds; the total recording length is not limited; the app shows the minimum per language and per style and what is still missing before upload.
- REQ-088 (implemented): Before upload the app checks that every style and language reaches its minimum and that every clip has its transcript; the same check applies before the trial run; training is not offered until the check passes.
- REQ-089 (implemented): All clips, transcripts and style labels are uploaded to the rented machine, and each file's checksum is verified there before training starts; a failed file is retried or reported.
- REQ-090 (implemented): Before any rental the training popup asks the owner each training choice (detail level quick/standard/detailed/maximum, GPU and memory, disk size, maximum price per hour, maximum run time, checkpoints to compare, languages, trial run (optional, before a full training), destroy after download; batch size and learning rate are advanced training questions), each with its default and its effect on time and cost; nothing is rented until the owner confirms. If destroy after download is turned off, the machine is kept after the download until its maximum run time or until the owner destroys it (REQ-012).
- REQ-091 (implemented): Offers show GPU model, GPU memory, system memory, disk size, host reliability, location, price per hour and the estimated total cost including the download of the model, read from the Vast.ai API or CLI.
- REQ-092 (implemented): Training and cloud rendering catch up after the app was closed: the job state is kept on disk; at the next start the app reconnects to a training or render still running, shows its progress and cost, downloads finished results (checkpoints or audio) after checksum checks, and resumes the normal flow.
