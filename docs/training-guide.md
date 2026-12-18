# Training guide

This guide explains how to make good training material for a new voice, what happens at each of the eight steps of the training, and where the trained voice is kept. Figures marked "estimate" are estimates, not measured values; they depend on the provider, the GPU and the recordings.

Business rules: [business-voices.md](business-voices.md).

## Good training material

- Record in a quiet room, with the microphone on the audio channel chosen in the app. Capture is mono at 48 kHz, with echo cancellation, noise suppression and automatic gain off.
- Set the gain on the audio card so that the peaks stay around -12 to -6 dBFS. The app marks clipped and too-quiet takes; read the marks and record again when you can.
- Read the sentences as written, in the tone the sentence asks for. Read each sentence as written; a take is capped at 60 seconds.
- Leave a short silence at the start and at the end of each take. The app trims silence at both ends, and a take with no quiet pause cannot have its background noise reduced.
- Keep the recording of each take. Takes are kept, so a better model can be trained later without recording again.
- Minimum material (estimate): about 30 minutes of Italian and 20 minutes of English, in one voice. Each emotional style needs at least 30 sentences per language. If one language gives poor results, one voice per language is the fallback.
- Clips are 3 to 15 seconds long. Use the script the app shows; every clip needs its transcript.
- Record every style and language in the recording step, which shows the minutes and the sentences still missing for each style.
- Recordings made with another tool can be imported as WAV or MP3 files. The app matches each file to a script sentence with its transcript; a file longer than 15 seconds is cut at pauses.
- 5% of the clips are kept out of training, for the comparison of the checkpoints.

## Step 1 Check the clips

- **What you see:** the app checks the clips on this laptop and lists the missing sentences, styles and transcripts, and any take rejected as silent.
- **What can go wrong:** a style or a language has fewer than its minimum sentences, or a clip has no transcript. Nothing is uploaded or rented until the check passes.
- **What to do:** record the missing sentences, or import the files that cover them, and run the check again.

## Step 2 Search the offers

- **What you see:** the app searches the offers of the provider with a GPU of at least 24 GB of memory, on a verified datacentre host, under your maximum price per hour.
- **What can go wrong:** no offer fits the filters, or the provider answers "too many requests". The search of each provider shows its own error.
- **What to do:** raise the maximum price, accept another GPU that has 24 GB, or try again later. The offer list is reused for 10 minutes for the same filter.

## Step 3 Confirm the price

- **What you see:** the chosen offer, its price per hour and the estimated total cost (estimate). The default spending limit is 6 USD per job; you can change it in Settings.
- **What can go wrong:** the price is above your limit, or the estimate is higher than you expected.
- **What to do:** choose another offer or confirm. Nothing is rented before you confirm.

## Step 4 Create the machine

- **What you see:** the machine is created from a pinned image, with a one-off SSH key for this job only.
- **What can go wrong:** the provider has no free machine at that moment, or the machine does not start.
- **What to do:** wait and try again, or choose another offer. Every rented machine is destroyed when its work ends.

## Step 5 Upload and check the transcripts

- **What you see:** the clips are uploaded, and a speech recogniser checks each transcript against the audio.
- **What can go wrong:** a transcript does not match its clip. The misreads are reported with their clip.
- **What to do:** correct the sentence or record the clip again, then start the training again.

## Step 6 Train the model

- **What you see:** the data is prepared, the model is trained with one checkpoint per epoch, and the test sentences are rendered for each checkpoint. A short trial on a few clips is offered first; you may skip it.
- **What can go wrong:** the training runs longer than the estimate, runs out of GPU memory, or stops with an error shown in the logs.
- **What to do:** read the logs. The app assumes 0.25 hours per epoch (estimate); a longer run costs more, so watch the cost so far, and stop the training with **Stop and destroy** if it goes beyond your limit.

## Step 7 Download and listen

- **What you see:** the checkpoints worth comparing are downloaded and their checksums are verified. Then you listen to the same test sentences from each checkpoint in **Listen and choose**.
- **What can go wrong:** the laptop is off or the app is closed when the training ends. The machine waits for the download window you chose (1 to 24 hours, 3 by default; estimate of the time needed for the download: 0.1 hours).
- **What to do:** keep the laptop on and the app open until the download is verified. Then choose the checkpoint that sounds best and assign it to an actor.

## Step 8 Destroy the machine

- **What you see:** as soon as the download is verified, the machine is destroyed, and the app asks you to confirm its removal.
- **What can go wrong:** the download window ends before the download, or the machine cannot be destroyed. The app warns before the window ends that results not yet downloaded will be lost with the machine.
- **What to do:** retry the download, or confirm the destruction when the app asks. The app lists every machine still active, so check that none is left billing.

## The voice folder

A trained voice is kept in its own folder, in the `voice-podcast/voices/<voice id>/` folder of your data folder. The model is saved there after step 7 is verified, and the folder does not depend on the app or its settings.

- `checkpoint/`: the model files of the chosen checkpoint.
- `reference.wav`: the default reference clip; its text is `reference_text` in `voice.json`.
- `references/<lang>/<style>.wav`: one reference clip per language and emotional style, used by the emotion tags.
- `references.json`: the text, length and source take of each clip.
- `voice.json`: the settings, the base model and runtime versions, and the SHA-256 of every file.
- `how-to-load.txt`: a plain text note on how to load the model with the same software versions.

Permissions on Linux: the folder is readable and writable only by you (mode 0700), and its files are readable only by you (mode 0600). The folder is not encrypted. Anyone with access to your account or to a copy of the folder can use the voice, so keep it private: the voice belongs to the person who recorded it, and using it needs that person's consent.

The folder is reusable outside the app: with the software versions written in `how-to-load.txt`, the model can be loaded from the `checkpoint/` folder without this application. To check that the files are intact, compare the SHA-256 of each file with `voice.json`. The folder is kept until you delete the voice.
