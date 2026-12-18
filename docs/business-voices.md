# Voices: recording, training and saved voices

The owner records his own voice once, in Italian and English. A voice model is trained on a rented GPU and then runs on the laptop for every episode. Training happens only when the owner asks for it. From 0.3.0 the owner can also bring recordings made outside the app.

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
- Each take is written to disk while it is recorded, so a crash loses at most the take in progress.
- Emotion script: the script is split into emotional styles (neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing), each with its own sentences in Italian and English, original or public domain, at least 30 sentences per style and language, shipped with the app. The styles are training material; per-line emotion control is not in 0.2.0 (a later version may add it). The recording step shows the style of each sentence, the minutes per style and language, and what is still missing.
- Before upload the app checks that every style and language has its minimum and that every clip has its transcript; it lists what is missing. Nothing is uploaded or rented until the check passes.

## Recordings made outside the app (0.3.0)

- The owner can record with any tool and import MP3 or WAV files chosen from the filesystem as training clips (REQ-099).
- The app matches each file to a script sentence by its transcript, with the speech recogniser of REQ-028. A file that matches no sentence is listed for the owner to assign. A file longer than 15 seconds is cut into clips at pauses; a file that cannot be cut is listed (REQ-100).
- Imported clips pass the same checks, minimums and consent rule as the clips recorded in the app (REQ-099).
- The recording step keeps showing what is still missing per style and language, and can export that list as a text file to read while recording outside the app (REQ-101).

## Script as a markdown document (0.4.0, 0.5.0)

- When the owner creates a voice, all the script sentences, in Italian and English, are kept as one markdown document (REQ-117). The recording step does not show it.
- Each emotional style is a `#` heading that says what to read and in which tone, for example `# Cheerful: read with a smile, a little faster`. The sentences of the style are list items below it. The text before the colon is the style name used as training label; the rest is an instruction for the owner (REQ-117, REQ-119).
- The owner downloads the same file to record outside the app and import the takes (REQ-118, REQ-099, REQ-127). The 0.4.0 button that opened it in a markdown application was removed in 0.5.0.
- Question of the owner, answered: it is possible in one document. The sentences need not be divided into several files, because the app groups them by the `#` heading of their style. The emotion is learned from the style groups, as in 0.2.0 (D29). A tone set per sentence is not in 0.4.0; it would need a marker on each sentence and is later work.

## Take cleaning and level (0.6.0)

Every take, recorded or imported (REQ-028, REQ-099), is cleaned and levelled before training, with filters only: no machine-learning model is used. The steps are rumble removal, reduction of steady background hiss and hum, trimming of silence at both ends, and gain so that the peak falls between -3 and -1 dBFS (D78). The take as recorded stays unchanged beside the cleaned copy (REQ-136). The cleaned copy is used for training whenever it exists. A silent take is rejected; a clipped or too-quiet take is reported and still used (REQ-137).

## Training

1. The app checks the clips locally and lists problems before anything is rented.
2. It searches Vast.ai offers with 24 GB of GPU memory on a verified datacentre host, under the price limit (see [business-cloud.md](business-cloud.md)).
3. The owner sees the price and confirms.
4. The instance is created from a pinned image with a one-off SSH key.
5. Clips are uploaded; transcripts are checked with a speech recogniser and misreads are reported.
6. Data is prepared, the model is trained (one checkpoint per epoch) and test sentences are rendered for each checkpoint.
7. The checkpoints worth comparing are downloaded and their checksums verified.
8. The instance is destroyed and its removal is confirmed.

0.3.0: there is no long-living storage. The checkpoints stay on the instance until the laptop has downloaded and verified them (step 7, as soon as the laptop runs), and step 8 destroys the instance at once after that. If the laptop is off, the instance waits for the waiting time chosen before the rental (REQ-102 to REQ-104).

The training popup has four steps: **Record**, **Send to a provider** (REQ-140), **Progress** (current step, bar, logs, cost so far, **Stop and destroy**) and **Listen and choose**. Closing the popup does not stop training; the sidebar button shows progress and reopens it.

**Listen and choose:** the same test sentences in Italian and English are rendered from several checkpoints. The owner picks the best one and assigns it to an actor.

A short trial training on a few clips is offered first and the owner may skip it; it proves the whole chain, including loading the result on the laptop.

Training questions: before any rental the popup asks the owner every choice the training needs, each with its default and its effect on time and cost: detail level (quick, standard, detailed, maximum; default standard), GPU model and memory (default 24 GB minimum), disk size, maximum price per hour, maximum run time, waiting time for the download (REQ-104), number of checkpoints to compare, languages to train, and the trial run (optional, before a full training). Batch size and learning rate are advanced questions. Offers show GPU, GPU memory, system memory, disk, host reliability, location, price per hour and the estimated total, from the Vast.ai API or CLI. Nothing is rented before the owner confirms.

Catch-up (training and cloud rendering): the state of a training job or a cloud render is saved on disk. If the app is closed, training goes on on the rented machine; at the next start the app reconnects, shows progress and cost, downloads the finished checkpoints after checksum checks, and lists every machine still active. A machine with no running job is flagged as idle and the owner is asked to destroy it. A machine whose results cannot be downloaded is kept, and keeps billing, until the owner retries the download or confirms destroying it, or until the waiting time chosen before the rental ends (REQ-104); from 0.3.0 the run-time limit no longer ends it, because it bounds only an unfinished job. The app warns before either end that unrecovered results will be lost with the machine (REQ-012).

The step-by-step guide for the owner, with what can happen at each step, is [training-guide.md](training-guide.md) (REQ-148).

## Saved voices

- A saved voice is a folder: model checkpoint, reference clip, settings, model and runtime versions. Versions are pinned, so an update cannot break an old voice.
- Every episode loads the voice from disk. Generation never starts a training.
- A voice can be exported and imported as one file, for backup on the external disk.
- Voice models are stored only on the owner's disk and in the backups he exports. They leave the laptop only for cloud rendering and, from 0.3.0, as a trained model left on its rented machine until the owner downloads it (REQ-039).
- A fine-tuned model holds one speaker, so each trained actor has its own model.
- From 0.6.1 the folder is portable and readable only by the owner (REQ-146, REQ-147).

## Consent and privacy

- The model can imitate the owner: keep it and its backups private.
- A voice of a real person other than the owner is accepted only after the owner records a written-consent confirmation (person's name and date), stored with the voice. The app does not verify it.
- Only the owner's voice, invented voices, or people who gave written consent are used.

## Requirements

- REQ-020 (implemented): The recording step gives one script sentence at a time, with previous, record or redo, play and next buttons; a level meter while recording; a histogram of the level of the take once one is recorded; minutes per language; resume later from the saved takes (REQ-121). Layout: REQ-124 to REQ-127. (0.5.0: replaces the 0.1.0 recording screen; the 0.1.0 wording is kept in the history of this file.)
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
- REQ-039 (implemented): Voice models are stored only on the owner's disk and in the backups he exports; they leave the laptop only for cloud rendering (REQ-081) and, until the owner has downloaded them, a trained model stays on its rented machine (REQ-102).
- REQ-085 (implemented): Each take is written to disk while it is being recorded, so an app or system crash loses at most the take in progress.
- REQ-086 (implemented): The training script is split into emotional styles (neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing), each with its own sentences in Italian and English (original or public domain), at least 30 sentences per style and language, shipped with the app; the recording step shows the style of each sentence and the minutes per style and language. The styles are training material only: 0.2.0 has no emotion control in the editor.
- REQ-087 (implemented): Each take is capped at 60 seconds; the total recording length is not limited; the app shows the minimum per language and per style and what is still missing before upload.
- REQ-088 (implemented): Before upload the app checks that every style and language reaches its minimum and that every clip has its transcript; the same check applies before the trial run; training is not offered until the check passes.
- REQ-089 (implemented): All clips, transcripts and style labels are uploaded to the rented machine, and each file's checksum is verified there before training starts; a failed file is retried or reported.
- REQ-090 (implemented): Before any rental the training popup asks the owner each training choice (detail level quick/standard/detailed/maximum, GPU and memory, disk size, maximum price per hour, maximum run time, checkpoints to compare, languages, trial run (optional, before a full training); batch size and learning rate are advanced questions), each with its default and its effect on time and cost, and the download waiting time (REQ-104); nothing is rented until the owner confirms. The machine is destroyed right after its results are verified on the laptop (REQ-103); the former destroy-after-download and keep-after-download choices are removed.
- REQ-091 (implemented): Offers show GPU model, GPU memory, system memory, disk size, host reliability, location, price per hour and the estimated total cost including the download of the model, read from the Vast.ai API or CLI.
- REQ-092 (implemented): Training and cloud rendering catch up after the app was closed: the job state is kept on disk; at the next start the app reconnects to a training or render still running, shows its progress and cost, downloads results waiting on rented machines after checksum checks (REQ-104), and resumes the normal flow.
- REQ-099 (implemented): Recordings made outside the app (MP3 or WAV, chosen from the filesystem) can be imported as training clips; they pass the same checks as the app's takes (REQ-026, REQ-088), and a voice that is not the owner's needs the written consent of REQ-038.
- REQ-100 (implemented): Each imported file is matched to a script sentence by its transcript (speech recogniser, as REQ-028); a file that matches no sentence is listed for the owner to assign; a file longer than 15 seconds is cut into clips of 3-15 seconds at pauses, and a file that cannot be cut is listed.
- REQ-101 (implemented): For each style and language the app shows the sentences still to record and the minutes still needed, counts imported clips toward the minimums (REQ-023, REQ-087), and exports that list as a text file on request.
- REQ-117 (implemented): When a voice is created, all script sentences, Italian and English, are kept as one markdown document saved in the voice's folder: a `#` heading per emotional style (`# <style name>: <what to read and in which tone>`) and the sentences of that style as list items. The document is no longer shown in the recording step; it is offered for download in Record externally (REQ-127).
- REQ-118 (implemented): The markdown document is downloaded with a button in Record externally (REQ-127), to a place the owner chooses, so that he can record outside the app and import the takes (REQ-099). The 0.4.0 button that opened it in the owner's markdown application is removed in 0.5.0.
- REQ-119 (implemented): The app reads the markdown document back. Each `#` heading must start with a known style name (REQ-086); each list item is a sentence of that style. Edits made outside the app are used by the recording step, the training labels and import matching (owner's answer Q3: edits made to the script file outside the app count); a sentence under no known style is listed as an error.
- REQ-146 (implemented): After the owner has downloaded and verified the trained model (REQ-102), the model is saved in the voice's folder (REQ-034) in a form that can be reused outside the app: the model files, the reference clip, the per-style reference clips (references/<lang>/<style>.wav and references.json), the settings, the pinned model and runtime versions, and a plain text note on how to load them. The folder does not depend on the app's own settings or database. The one-file export (Saved voices) holds the same content.
- REQ-147 (implemented): The voice folder is readable only by the owner (folder 0700, files 0600 on Linux). The model is never written to a log and is never sent to a provider after the download, except for cloud rendering (REQ-039). It is kept until the owner deletes the voice. The data at rest is not encrypted in 0.6.1.
- REQ-148 (implemented): A training material guide (`docs/training-guide.md`) explains how to make good training material for a new voice, and for each step of the training (the eight steps of Training) what the owner sees, what can go wrong and what to do. Figures in it are marked as estimates.
- REQ-121 (implemented): Training data folder: every take is saved to disk as soon as it is recorded, in a training-data folder inside the app's data folder (outside any git project, REQ-093), with one subfolder per voice name. If the app closes, the saved takes stay; when the voice is opened again, recording goes on from the first sentence without a take.
- REQ-122 (implemented): A voice can be renamed in the recording step; its subfolder is renamed with it and its takes are kept. The name rules of REQ-051 apply, and a name already used by another voice is refused. Voice names from earlier versions that break the rules are migrated to them. A voice can be deleted in the same step: its takes are kept as "takes without a voice" and removed only with "Delete takes" after a confirmation (owner's answer Q2).
- REQ-123 (implemented): The audio input choice lists only the devices that are microphones (inputs); outputs and other devices are not listed. The choice shows the device in use.
- REQ-124 (implemented): Completion bar per language at the top of the recording step: three coloured sections of the script, red for the sentences not yet in a sufficient style, yellow for the sentences in styles with at least the minimum of REQ-023 but not complete, green for the sentences in complete styles. Hovering a section shows the sentences recorded over the total of the language.
- REQ-125 (implemented): Style row under the bar, for the chosen language: one button per emotional style, red while it has fewer than the minimum of REQ-023 (30 sentences, D30), yellow when it has the minimum but is not complete, green when all its sentences are recorded. Clicking a style selects it, outlines it in a blue neon colour, and shows one of its missing sentences.
- REQ-126 (implemented): Sentence panel under the style row: the sentence and its style, the buttons previous, record or redo, play and next (REQ-020); once a take exists, a histogram of its level is shown beside the sentence.
- REQ-127 (implemented): A collapsed Record externally section at the end of the recording step explains how to record outside the app: in one file with all sentences, or in several files with at most one file per style (REQ-099, REQ-100). It has a button to download the markdown script (REQ-118) and a button to select and upload one or more files; uploaded files are matched as in REQ-028 and REQ-099.
- REQ-135 (implemented): Every take is cleaned and level-normalised by filters only (no machine-learning model) before training: rumble below the voice removed, steady background hiss and hum reduced, silence trimmed at both ends, gain set so that the peak falls between -3 and -1 dBFS. The cleaned copy is the one used for training (0.6.0, D78).
- REQ-136 (implemented): The take as recorded or imported is kept unchanged beside its cleaned copy. A switch in Settings turns the cleaning off (default: on); with it off no cleaned copy is made and the take is used as recorded. Takes saved before 0.6.0 are cleaned only when the owner asks for it; they are not reprocessed by default.
- REQ-137 (implemented): A take that is silent, clipped (peak at full scale) or too quiet to reach the window without amplifying noise is marked in the recording step with its reason, and it is listed with the problems of the local check before any rental (REQ-010). A take that is both clipped and too quiet shows one verdict only. A silent take is rejected: it is not used for training and the owner records it again. A clipped or too-quiet take is reported but still used; the owner decides whether to redo it.

## Known limits (0.6.0)

- The cleaning queue is in memory. Cleaning not finished when the app is closed is not resumed at the next start: a new take is cleaned when it is queued, an older take is cleaned only on request.
- The control that asks for the cleaning of older takes is not yet in the recording step (the cleaning function exists); to be added (Future work).
- Whether the filter steps colour or damage the voice is judged by listening only (R28); the Settings switch (REQ-136) is the fallback.
