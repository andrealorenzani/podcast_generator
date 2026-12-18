# Business

Index of the business documents. Detail is in the sub-documents linked below.

## Purpose

A program that runs on one laptop and turns a written dialogue into a podcast audio file, in Italian or English. The voices are the owner's own voice (a voice model trained once from his recordings), other voices trained the same way, or voices described in words. The owner writes the episode in a large text editor, presses **Encode**, and gets the audio later, on the laptop or on a rented cloud GPU.

The podcast is meant to earn money, so every model and library shipped must allow commercial use.

## Users

- **Owner (only user in 0.1.0):** Andrea Lorenzani, on one laptop (HP Pavilion 15, Ubuntu 24.04, Intel i7-1065G7 with 4 cores, 15 GiB RAM, no usable GPU, 56 GB free disk at planning time). He records with a professional microphone and an external audio card.
- Other people, other computers and multi-user use are not planned.

## Problems solved

- Writing a multi-speaker episode without recording every line by hand.
- Recording the owner's voice **once**, then reusing it for every episode ("train once, reuse").
- Keeping the cost of rented GPUs under control (price, time and total spending limits, guaranteed destruction of rented machines).
- Keeping the episode text safe while it is written (autosave, undo, resume after a crash).

## Features

Each feature is a set of requirements (REQ lines) in the sub-documents.

| Area | What it does | Document |
|---|---|---|
| Local app and settings | One local native Rust desktop program with its own window (0.4.0; replaces the web page of 0.1.0-0.3.0), key storage, settings, dependency install, local speed check | this file, section Requirements |
| Cost safety and cloud | Price and time limits, confirmation, destruction of rented machines, leftover check, cloud rendering, download and waiting time of results (0.3.0); four GPU providers: Vast.ai, GPU.ai, Packet.ai, RunPod (0.4.0); background offer search for the Send to a provider forms (0.6.0) | [business-cloud.md](business-cloud.md) |
| Voices | Recording, recordings made outside the app (0.3.0), recording script as a markdown document (0.4.0), take cleaning and level (0.6.0), training on a rented GPU, listen and choose, saved voices, backup, consent | [business-voices.md](business-voices.md) |
| Editor and episodes | Main window, three text formats, actors, overlaps and interruptions (0.3.0), rendering on the laptop, disclosure note | [business-editor.md](business-editor.md) |
| Episode generator (planned 0.7.0) | The owner's tool that writes a first script draft from a topic, a length and two or more actors, with web searches per personality; not part of the desktop program | [business-episodes.md](business-episodes.md) |

## Requirements

- REQ-001 (implemented): The app is one local native Rust desktop program with its own window, opened from the desktop launcher or the application menu. It has no web page, no browser and no local web server, and no terminal is needed to use it. (0.4.0: replaces the web page of 0.1.0-0.3.0, owner's correction.)
- REQ-002 (implemented): The Vast.ai API key is kept in the system keyring, or in a file readable only by the owner (mode 0600); it is never written to a log and never sent to a rented machine.
- REQ-003 (implemented): The Settings popup holds the Vast.ai API key, the Vast.ai credit, the cost limits (REQ-011), the dependency install (REQ-004), the disk check (REQ-004), the local speed check (REQ-005), the model size (REQ-006) and the pronunciation list (REQ-071).
- REQ-004 (implemented): The app installs the Python environment with pinned versions in one action, and before installing it checks that at least 35 GB of disk space is free (the planning estimate is 20-35 GB).
- REQ-005 (implemented): The app measures the local generation speed and memory use of the chosen model and shows the ratio of processing time to audio time.
- REQ-006 (implemented): The model size is selectable: Qwen3-TTS 1.7B Base (default) or 0.6B Base, both Apache-2.0.
- REQ-007 (implemented): Local generation takes at most 5 hours per hour of audio on the owner's laptop; when a measured job is slower, the app says so and offers cloud rendering (REQ-080) without switching by itself.
- REQ-008 (implemented): The app works only with Italian and English: scripts, text normalisation and pronunciation lists exist for these two languages.
- REQ-107 (implemented): Every function the owner has in the app stays available in the native window: the settings, the main window, the popups, the recording, training, cloud and encoding screens, with the same texts, progress and warnings. Changing the user interface drops no function.
- REQ-120 (implemented): The launcher. On Linux the app writes its own desktop entry (pointing at the running program) when it is missing or changed, so the program appears in the application menu. The release files include a macOS application bundle and a Windows build with a shortcut, both made by CI, unsigned and not tested by the owner. No installer is offered in 0.4.0 (a per-user installer is later work, see the roadmap).
- REQ-141 (implemented): The README starts with a table of contents of all its chapters, placed just after the badges; each entry links to its chapter.
- REQ-142 (implemented): The README's Usage chapter links to the script guide (`docs/script-guide.md`), which gives every detail needed to write a script: the three text formats with examples, actor names, overlap, interruption and emotion marks, the YAML layout, the list of emotion tags, and each error the app reports with its fix.

## Key decisions

- **Scope of 0.1.0:** the full plan is implemented in one version (owner's request). The plan's stop points ("decide after phase 0 and phase 2") become acceptance steps for the owner after the release, not gates in the code. Live paid steps (one real rental, one cloud render) are run by the owner with his approval; automated tests use a fake Vast.ai server only.
- **Local first:** generation runs on the laptop by default; cloud rendering is an explicit per-episode choice.
- **Train once:** generation never starts a training; training runs only when the owner asks (REQ-033 in the voices document).
- **Model:** Qwen3-TTS 1.7B Base (Italian and English, Apache-2.0) is the first choice; 0.6B is selectable (REQ-006).
- **Rejected models:** XTTS-v2 (Coqui Public Model License, non-commercial); Piper (not natural enough for the owner). Chatterbox Multilingual (MIT, licence and Italian quality to verify) is the fallback and is **not** built.
- **Text formats:** plain text (`Name:`), YAML (`discussion` list) and XML (actor name as tag), all read into the same list of turns.
- **Actors:** at most 5; each is a voice model or a voice description, never both.
- **Licence rule:** every shipped model and library must allow commercial use; the licence of the third-party C runtime for local generation is not verified and is an open question (see the roadmap).
- **Disclosure:** exports carry a note that the voices are synthetic (REQ-079); the legal rules of podcast platforms and of the EU artificial-intelligence regulation are the owner's responsibility and are not checked by the app.
- **Cost defaults (assumption):** maximum price 0.60 USD per hour, maximum run time 6 hours, spending limit 6 USD per job, reserved before each rental as price per hour times maximum run time plus waiting time; all editable in Settings.
- **Version 0.2.0 (implemented, tested with a fake Vast.ai server only; owner's request):** an emotional recording script with takes written to disk; training and podcast cloud rendering on Vast.ai with every option selectable before the rental and the real cost read from Vast.ai; training questions before each rental; catch-up after the app is closed; idle machines flagged; the key kept off the project. The model size is chosen only at training; cloud rendering uses the voice's own size. Emotions are recorded as training material; per-line emotion control is not in 0.2.0 and a later version may add it. See REQ-085..095 in [business-voices.md](business-voices.md) and [business-cloud.md](business-cloud.md).
- **Version 0.3.0 (implemented, tested with fakes only; owner's request):** (a) overlapping voices and interruptions in the three text formats (REQ-096..098); (b) training from recordings made outside the app, with the app telling what to record (REQ-099..101); (c) no long-living storage: training results and rendered episodes stay on the rented machine until the owner's laptop downloads and verifies them, then the machine is destroyed at once; each rental asks how long the machine may wait for the download (preset 3 hours), after which it destroys itself (REQ-102..106; REQ-011, 012, 013, 015, 039, 081, 090 and 092 change; a finished machine waits its full waiting time even past the maximum run time). Reason: the owner accepts that the machine keeps billing while it waits, rather than relying on a storage that Vast.ai may not offer.
- **Version 0.5.0 (implemented, tests with fakes only; owner's request):** (a) training data saved to disk per voice, so nothing is lost if the app closes, and voices can be renamed (REQ-121, REQ-122); (b) a clearer recording step: microphone list, completion bars and style row, no script view, a Record externally section (REQ-020, REQ-123 to REQ-127, REQ-117, REQ-118); (c) a clearer training and rental form: dropdowns with the best default and a Check costs estimate (REQ-095, REQ-128 to REQ-131); (d) Save text and automatic reformatting on format change (REQ-133, REQ-134); (e) the GPU encoding options as the training ones (REQ-132).
- **0.5.0 readings of the requirements, accepted by the owner's product decision:** the app's own options (maximum price per hour 0.25 to 3 USD, run time and waiting time 1 to 24 hours, batch size 1 to 16, four learning rates, detail level, passes, speech model) are fixed lists; only the provider's options come from its offers, and a provider field with no choice reads "provider decides" (REQ-130); the render form shows the rental options and Check costs only, not the training options, because the cloud render uses the voice's own model (REQ-132); voice names follow the actor-name rules and old names are migrated (REQ-122); a voice can be deleted, its takes are kept until "Delete takes" is confirmed (REQ-122); Check costs is a separate button next to "Show offers and cost" (REQ-131).
- **Version 0.4.0 (implemented, tested with fakes only; owner's request):** (a) the user interface is native Rust, not a web page (REQ-001, REQ-107); (b) GPU.ai, Packet.ai and RunPod join Vast.ai as providers, under the same cost-safety rules: selectable offers, costs shown before renting, destruction as soon as the result is downloaded, catch-up after a restart, keys kept secret (REQ-108..115); (c) a git-ignored comparison of the GPU providers (REQ-116); (d) the recording script shown as one markdown document, with a `#` heading per tone, openable in a markdown application (REQ-117..119). Answer to the owner's question on (d): possible in one document, no need to divide the sentences into several files; see [business-voices.md](business-voices.md).
- **Version 0.6.0 (implemented, tests with fakes only; owner's request):** (a) every training take is cleaned and levelled with filters only, no machine-learning model, the raw take kept beside it (REQ-135..137); (b) the offers of the providers with a key are searched in the background when Train a voice model is clicked and renewed at each Send to a provider, which lists only the providers with a coded integration (REQ-138..140).
- **0.6.0 readings of the requirements, accepted:** the cleaned copy is used whenever it exists; a silent take is rejected, a clipped or too-quiet take is reported and used; the cleaning queue is in memory, so unfinished cleaning is not resumed after the app closes (older takes are cleaned only on request); HTTP 429 from a provider is waited for up to 30 seconds, then fails; an offer list is reused only for the same filter and under 10 minutes (D82..D85, business-voices.md and business-cloud.md).
- **Version 0.6.1 (implemented, tests with fakes and the guide tests; owner's request):** (a) a table of contents in the README and a script guide linked from Usage (REQ-141, REQ-142); (b) an emotion tag for each emotional style, usable in the script in the three formats (REQ-143..145); (c) the trained model kept in a portable voice folder, readable only by the owner (REQ-146, REQ-147); (d) a guide to making good training material and to each training step (REQ-148).
- **Version 0.7.0 (implemented; owner's request; live run not yet verified):** an episode generator, an owner's tool outside the desktop program, that writes a script draft from a topic, a length and two or more actors; the decisions are in [business-episodes.md](business-episodes.md) (REQ-149..156).

## Out of scope

- Several users, accounts, online publishing or podcast hosting.
- Systems other than Ubuntu 24.04 on the owner's laptop (other platforms may build but are not tested).
- Chatterbox fallback and any model other than Qwen3-TTS.
- Legal checks (consent validity, platform disclosure rules).
- Automatic switching between local and cloud rendering.
- An explicit cut-point mark for interruptions (the cut is at the middle of the previous turn in 0.3.0).
- A web page or browser interface in any form (0.4.0 replaces it with the native window).
- A per-sentence tone mark in the script (0.4.0: one tone per style heading; a per-sentence tone is later work).
- Live rentals on GPU.ai, Packet.ai and RunPod during development (owner's approval only).
- An installer for any operating system in 0.4.0 (launcher only, REQ-120; a per-user installer is a later version).

## Delivery phases (from the plan)

| Phase | Work | Done when | Money |
|---|---|---|---|
| 0. Local test | Record 1-2 minutes; clone without training in both languages; invented second voice; speed and RAM for 1.7B and 0.6B | Owner has heard samples and seen real speed figures (speed check REQ-005) | No |
| 1. Editor and recorder | Local server, main window, three text formats, Settings, recording step, Italian and English scripts | The same dialogue is read correctly in all three formats; both sets recorded | No |
| 2. Training | Vast.ai client, cost limits, training scripts, rest of the training popup, model files and backup | A saved voice runs on the laptop; no instance left | Yes (one real rental, owner approval) |
| 3. Encoding | Encoding popup (local), several actors, description voices, queue, resume, export | A 10-minute episode with a trained and a described voice survives an interruption and completes, in each language | No |
| 4. Cloud encoding | "Send to Vast.ai" choice | The same episode renders in the cloud; no instance left | Yes (owner approval) |
| 5. Polish | Pronunciation list, redo a line, usability pass, install script, README | Usable without a terminal | No |

Acceptance that tests cannot check: the voice sounds like the owner and natural (owner listens); the dialogue is read correctly; the laptop speed meets REQ-007 on the real machine.

## Known limitations

- Voice quality and naturalness are judged by listening only.
- Local speed is unknown until measured on the owner's laptop.
- Vast.ai behaviour (instance timer, key scopes, host names) is to be confirmed against the live service.
- Live rentals are not exercised by automated tests.
- Current (0.2.0): a training result is lost if its machine is destroyed before the owner downloads it; a machine whose download fails is kept and keeps billing until the owner retries or destroys it, or until the run-time limit ends it; the app warns before that moment.
- Current (0.2.0): no per-line emotion control in the editor; the emotions shape the voice only through the training takes.
- 0.3.0: results wait on the rented machine for the waiting time chosen per rental (preset 3 hours); a finished machine waits that full time even past the maximum run time; after that the machine destroys itself and unrecovered results are lost.
- 0.3.0 accepted deviations (owner): overlap lowers the earlier voice only while both voices are heard (REQ-097); a long imported file is cut at its longest pauses (REQ-100); at start-up the app destroys without asking a machine whose results are already downloaded (REQ-014, REQ-092).
- 0.4.0: the GPU providers GPU.ai, Packet.ai and RunPod are verified by fake-server tests only until the owner approves live checks; their documented behaviour (timer, destruction, cost reading) may differ from Vast.ai (REQ-112). Packet.ai has no destroy timer and no cost reading documented: a machine bills until the owner destroys it if the laptop is off. GPU.ai has one deadline per rental: an unfinished job bills to the end of its window (REQ-111). RunPod's exit termination and SSH path are unverified live. The owner is warned before each rental.
- 0.5.0: the new recording screens, the microphone list (REQ-123, depends on the operating system's reporting) and the Check costs forecast (REQ-131, an estimate; the forecast time may differ from the real time) are to be checked by the owner on his laptop and against a real rental.
- 0.6.0: the cleaning queue is in memory; cleaning not finished when the app closes is not resumed, and older takes are cleaned only on request, with no request control yet in the recording step (business-voices.md, Known limits). Offer searches are read-only and depend on the providers' answers (REQ-139).
- 0.6.1: how audible an emotion tag is depends on the voice model and is judged by listening (business-editor.md, R30).
- 0.4.0: the Linux launcher is the only launcher; macOS and Windows builds are made by CI, unsigned and not tested by the owner, with no installer (REQ-120).

## Sub-documents

- [business-voices.md](business-voices.md): recording, recordings made outside the app, training, saved voices, consent, requirements.
- [business-cloud.md](business-cloud.md): cost safety, rented machines, download and waiting time of results, leftover check, cloud rendering.
- [business-editor.md](business-editor.md): main window, text formats, overlaps and interruptions, emotion tags, actors, rendering, disclosure.
- [business-episodes.md](business-episodes.md): the episode generator (0.7.0, implemented): inputs, how an episode runs, requirements REQ-149..156, decisions, risks.
- User guides, written from REQ-142, REQ-145 and REQ-148: [script-guide.md](script-guide.md) (writing a script, with an example prompt for a text-generation tool) and [training-guide.md](training-guide.md) (making training material, and what happens at each training step).
