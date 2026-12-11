# Recording, training data and forms (0.5.0 design)

Back to the [architecture overview](architecture.md). Requirements: REQ-020, REQ-117..134 in [business-voices.md](business-voices.md), [business-cloud.md](business-cloud.md) and [business-editor.md](business-editor.md). Status: planned for 0.5.0.

## Training data folder

- Every take is written to disk as it is recorded (as in 0.4.0) in a `training-data` folder inside the app's data folder, with one folder per voice, named with the voice name (name rules of REQ-051, compared ignoring case, so the name is always a safe folder name).
- The app finds a voice's folder by the voice's identifier stored in `set.json` inside it, not by its name. A folder renamed by hand is found again at the next start or opening of the recording step; two folders with the same identifier are refused and listed.
- A missing folder (moved or deleted outside the app) is reported with its expected name; recording waits until the owner restores it or confirms a new start. Nothing is deleted silently.
- Renaming a voice renames its folder, then updates its name in `set.json` (and in the trained voice, if any). A name already used by another voice is refused.
- Recording resumes at the first sentence without a take, in script order.
- Upgrade from 0.4.0: the takes folders `recordings/<id>/` move once to `training-data/<name>/` at start-up. Moves are per voice, never copies, and a failed move leaves the folder where it was. Back up the data folder before the first start of 0.5.0.
- Deleting a voice does not delete its takes: they are listed as "takes without a voice" and removed only with "Delete takes" and a confirmation (owner's answer Q2).

## Recording step

- Top: one completion bar per language. Three coloured sections by sentence count: red (sentences in styles with fewer than 30 recorded takes, the minimum of REQ-023), yellow (styles with at least 30 but not complete), green (complete styles). Hover shows recorded over total.
- Style row for the chosen language: one button per emotional style, red below 30, yellow at 30 or more but not complete, green when complete. The selected style has a blue neon outline and shows its first missing sentence.
- Sentence panel: the sentence and its style, previous, record or redo, play and next buttons. After a take, a histogram of its level (12 bins of 5 dB from -60 to 0 dBFS, with the peak) sits beside the sentence. The level meter stays while recording.
- Microphones: the choice lists only microphones and headsets (devices with an input direction, not speakers, headphones or virtual routes); the device in use is marked. If the rule leaves nothing, all inputs are listed with a note. The rule is checked on the owner's laptop (risk R27).
- Record externally (collapsed, at the end): explains recording outside the app, in one file or in several files with at most one file per style; "Download script" saves a copy of the markdown script to a chosen place; "Upload" selects one or more files (as imports, REQ-099).
- The markdown script is not shown in the recording step any more; the 0.4.0 button that opened it in another application is removed.

## Training and rental forms

- Every option that is sent to a rented machine is a dropdown (a choice model in `app`): provider fields (provider, GPU model, memory, disk) are filled only with the values of the offers the provider gives; app fields (maximum price per hour, maximum run time, waiting time, detail level, passes, speech model, batch size, learning rate) use the app's own fixed lists.
- The default is chosen once per form: among offers that fit the speech model and the files, the owner's last settings for that provider are kept when they still fit; otherwise the cheapest offer; ties by reliability, then price.
- At confirmation the rental uses exactly the values of the quote; a value that is no longer offered stops the rental before anything is created.
- Check costs estimates, before any rental, the total cost and the forecast time: setup, upload of the files, training or rendering, and download. The time is shown as a range (0.7 to 1.5 times the estimate) and labelled "estimate". The speed used is the one measured on the same GPU model, otherwise an assumed value labelled as such. Check costs creates nothing; Confirm issues the quote as before.
- Encode episode on a provider shows the rental options and Check costs; passes, languages, trial run and the speech model do not apply to rendering (the voice keeps its own model size).

## Text

- Save text writes the episode text in the current format to a file the owner chooses, atomically; the editor text is not changed.
- A format change rewrites the text into the new format with the same turns and overlap or interruption marks; comments and layout are not kept. If the text has errors in its current format, nothing changes and the problems are shown.

## Requirements in this design

REQ-020 (recording step), REQ-117 (document kept, not shown), REQ-118 (download), REQ-121..127 (folder, rename, microphones, bar, style row, panel, external), REQ-128..132 (training and render options, dropdowns, Check costs), REQ-133..134 (save and reformat). The decisions and the test plan are in the architect's notes.
