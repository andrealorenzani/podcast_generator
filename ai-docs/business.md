# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-33 (11 lines; 0.3.0 marks in table)
- docs/business.md § Requirements — L34-44 (11 lines; REQ-001..008)
- docs/business.md § Key decisions — L45-59 (15 lines; 0.2.0 bullet, 0.3.0 bullet at L58)
- docs/business.md § Out of scope — L60-68 (9 lines)
- docs/business.md § Delivery phases (from the plan) — L69-81 (13 lines)
- docs/business.md § Known limitations — L82-92 (11 lines; 0.3.0 line L90; accepted deviations L91)
- docs/business.md § Sub-documents — L93-97 (5 lines)
- docs/business-cloud.md § Cloud use and cost safety — L1-4 (4 lines)
- docs/business-cloud.md § Rules — L5-16 (12 lines; 0.3.0 download and waiting bullet L15)
- docs/business-cloud.md § Requirements — L17-39 (23 lines; all implemented, D51/D52 built)
- docs/business-cloud.md § Known limits — L40-45 (6 lines)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-4 (4 lines)
- docs/business-voices.md § Recording — L5-19 (15 lines; emotion script L17 built)
- docs/business-voices.md § Recordings made outside the app (0.3.0) — L20-26 (7 lines)
- docs/business-voices.md § Training — L27-49 (23 lines; 0.3.0 step note L38, training questions L46, catch-up L48)
- docs/business-voices.md § Saved voices — L50-57 (8 lines)
- docs/business-voices.md § Consent and privacy — L58-63 (6 lines)
- docs/business-voices.md § Requirements — L64-96 (33 lines; REQ-020..039, REQ-085..092, REQ-099..101; all implemented in 0.3.0)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Overlaps and interruptions (0.3.0) — L45-53 (9 lines)
- docs/business-editor.md § Actors — L54-61 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L62-75 (14 lines)
- docs/business-editor.md § Disclosure — L76-79 (4 lines)
- docs/business-editor.md § Requirements — L80-115 (36 lines; REQ-040..053, REQ-060..065, REQ-070..079, REQ-096..098 implemented in 0.3.0)
- docs/business-editor.md § Known limits — L116-119 (4 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan: models, Vast.ai API, formats, pipeline, verify list). Read by path when a task needs it.

Line ranges were set by hand at the 0.3.0 PLAN (no shell available to the PM); refresh with `scripts/doc-index.sh` when a shell is available.

## Requirements
- REQ-001..008 (implemented): local app, key storage, settings, dependencies, speed check, model size, speed target, languages (docs/business.md).
- REQ-010..016 (cloud; all implemented, D51/D52 built in 0.3.0): cost safety, Vast.ai credit (docs/business-cloud.md).
- REQ-020..039 (implemented; REQ-039 text changed in 0.3.0): recording, training, saved voices, consent, privacy (docs/business-voices.md).
- REQ-040..053, REQ-060..065, REQ-070..079: main window, formats, popups, actors, encoding and disclosure (docs/business-editor.md).
- REQ-080..095 (all implemented; REQ-081, REQ-090, REQ-092 text changed in 0.3.0): cloud rendering, recording to disk, emotion script, no total length limit, upload check, training questions, offers, catch-up (docs/business-voices.md, docs/business-cloud.md).
- REQ-096..098 (implemented 0.3.0): overlaps and interruptions in the three formats, rendering rule, checks (docs/business-editor.md).
- REQ-099..101 (implemented 0.3.0): recordings made outside the app, matching to sentences, missing-material list (docs/business-voices.md).
- REQ-102..106 (implemented 0.3.0, rewritten D47/D48): no long-living storage; results stay on the rented machine until downloaded and verified, then machine destroyed at once; per-rental download waiting time (preset 3 h, then self-destruct); no owner key or storage key on the machine; waiting-time cost (docs/business-cloud.md).
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Next free ID: REQ-107.
- 0.2.0 STATUS (kept): all of REQ-014, 023, 027, 084..095 implemented with fake-server tests only (no live Vast.ai rental).

## Decisions (with reasons)
- D1..D16: see the 0.1.0 decisions kept in docs/business.md history (scope, live paid steps not run by agents (D2), local first (D3), Qwen3-TTS (D4), Chatterbox not built (D5), speed bound (D6), cost defaults (D7), key storage (D8), consent (D9), disclosure (D10), platform (D11), single user (D12), actor names (D13), disk 35 GB (D14), cheapest offer (D15, superseded by D25), acceptance by tests (D16)).
- D17 A REQ is implemented when its automatable part has a fake-based test (0.1.0 STATUS).
- D18 0.2.0 scope = owner's request (recording to disk, emotion script, upload check, training questions, offers, catch-up, key off project, cost from Vast.ai, selectable options).
- D19 Questions for the owner are asked in the app, at the moment of each training choice (REQ-090), not in chat.
- D20 Rust latest stable and library updates before the release: a development-process rule for principal-engineer and architect, not a product REQ. [MINOR]
- D21 No real Vast.ai rental, no paid storage and no money spent during development: fake server and fake storage tests only (extends D2; owner's instruction for 0.2.0 and 0.3.0).
- D22 Emotional styles default: neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing; each with its own sentences in IT and EN; minimum 2 minutes per style per language, on top of the overall minimum (30 min IT, 20 min EN). [MINOR]
- D23 Recording length has no maximum (REQ-087); the minimum targets remain as guidance (REQ-023).
- D24 Training detail presets quick / standard / detailed / maximum, default standard; exact parameters chosen by the architect, time/cost effect shown to the owner. [MINOR]
- D25 Cloud rendering: cheapest offer that fits the model is preselected; any offer shown can be chosen (REQ-095).
- D26 Idle and finished machines: flagged; asked before destroying; never destroyed silently with unrecovered results. Partly superseded by D41 (results go to storage, machine destroyed after verified copy).
- D27 Cost limit defaults 0.60 USD/h and 6 h unchanged; the 5 USD per job default is superseded by D52; longer recordings may raise cost, owner edits in Settings. [MINOR]
- D28 (owner Q1, 0.2.0): base model size chosen only at training; cloud render uses the voice's own pinned size.
- D29 (owner Q2, 0.2.0): emotions are training material only; no per-line emotion tag in 0.2.0.
- D30 (architect, via owner): at least 30 sentences per style and language (660 minimum). [MINOR]
- D31 (0.2.0 STATUS, owner accepted): each take capped at 60 s; total recording length not limited.
- D32 (owner): completeness check (REQ-088) also before the trial run; trial run optional (REQ-090).
- D33 (owner): batch size and learning rate are advanced training questions (REQ-090).
- D34 (owner): catch-up (REQ-092) covers cloud rendering as well as training.
- D35 (owner): the app refuses a data folder inside a git project (REQ-093).
- D36 (0.2.0, owner): machine whose results cannot be downloaded is kept and keeps billing until retry or destroy, or run-time limit. 0.3.0: still holds while results wait for download, ended by the waiting time (D48) only; the run-time limit no longer ends a finished machine (D51; REQ-012).
- D37 (PM, 0.3.0 PLAN; SUPERSEDED by D47): machine destroyed as soon as results were in storage; the destroy/keep-after-download choices left REQ-090 (kept: the machine is destroyed right after the verified download, REQ-103).
- D38 (PM, 0.3.0 PLAN; SUPERSEDED by D47): storage held only results (checkpoints, rendered episodes); clips and text not kept. Results now stay on the machine, which holds the same set.
- D39 (PM, 0.3.0 PLAN; SUPERSEDED by D50): storage cost counted toward the spending limit; now the waiting-time cost does.
- D40 (PM, 0.3.0 PLAN; SUPERSEDED by D47): job-scoped write-only storage credential; no storage now. The owner's key and the Vast.ai key never reach the machine (REQ-105, extends REQ-002).
- D41 (PM, 0.3.0): changed REQ-012, 015, 039, 081, 090, 092 to (planned) because their text changes; REQ-012 keeps the machine only when the storage copy fails. Reason: owner's request; the rented machine must be killed early and the model must survive it.
- D42 (PM, 0.3.0): overlap and interruption defaults: marked turn starts at the middle of the previous turn's audio; overlap lowers the previous voice by 6 dB while both play; interruption stops the previous voice with a ~20 ms fade. Marks `[overlap]`/`[interrupt]` at the start of the text (plain, YAML) and `overlap="yes"`/`interrupt="yes"` attributes (XML). Explicit cut-point marks are future work. [MINOR: owner gave no syntax or cut rule.]
- D43 (PM, 0.3.0): recordings made outside the app are matched to sentences by transcript (speech recogniser, REQ-028); unmatched files are listed for manual assignment; files over 15 s are cut at pauses; the missing-material list can be exported as text. [MINOR: the owner asked only that the app say what to record.]
- D44 (PM, 0.3.0): fixes from the owner's list handled by others: the workflow-cloning check and the Vast.ai-key read block are workflow changes (command, /change-workflow); the README poem and build badge are the documenter's; the three unmaintained dependencies are principal-engineer / architect work (R13). Product docs only fixed the "planned 0.2.0" wording for built features.
- D45 (PM, 0.3.0): version 0.3.0 scope = owner's three product requests (overlaps, external recordings, long-living storage) plus the fixes listed in D44 that are not product work.
- D46 (owner Q3, 0.3.0 REFINE 1; SUPERSEDED by D47): Vast.ai's own storage. The architect found a Vast volume is tied to one physical host, so it does not meet the requirement (docs/architecture-cloud-storage.md).
- D47 (owner, 0.3.0 REFINE 2, answer 1): no long-living cloud storage at all (no Vast volume, no bucket). The rented machine stays alive until the trained model or the podcast is downloaded and verified on the laptop, then it is destroyed at once. Applies to training and cloud rendering. Owner accepts the billing risk: "better to keep the machine alive, even with the risk of losing a bit of money". Rewrote REQ-102..106; REQ-012, 015, 039, 081, 090, 092 point to the same rule.
- D48 (owner, 0.3.0 REFINE 2, answer 2): a finished machine waits for the download for a waiting time asked in the app per rented job, preset 3 hours; after it the machine destroys itself and its results are lost. Asked with the other rental choices (REQ-104).
- D49 (PM, 0.3.0 REFINE 2): the app downloads as soon as a job finishes and the laptop runs; the waiting time matters only when the laptop is off or the app closed (catch-up at next start, REQ-092). Kept training step 7/8 order. [MINOR]
- D50 (PM, 0.3.0 REFINE 2): the waiting-time cost (price per hour times waiting time) is estimated with the rental, read after, and counts toward the spending limit (REQ-106, REQ-011). No maximum for the waiting time is set; the spending limit caps it. [MINOR]
- D51 (owner, 0.3.0 after build; supersedes the run-time end of D36/D48 for finished machines): a finished machine always waits the full chosen waiting time for the download, even past the maximum run time; the maximum run time bounds only an unfinished job. Changed REQ-011, REQ-012, REQ-013; built by the principal-engineer and implemented (confirmed by the coordinator). Index of wording: docs/business-cloud.md Requirements.
- D52 (owner, 0.3.0 after build): default spending limit 6 USD per job (was 5, D27). The reservation before each rental is price per hour times (maximum run time + waiting time); a rental over the limit is blocked (REQ-011, REQ-106). Changed REQ-011.
- D53 (owner, 0.3.0, accepted deviations, not to be fixed): (a) overlap lowers the earlier voice only while both voices are heard (REQ-097); (b) a long imported file is cut at its longest pauses (REQ-100); (c) at start-up a machine whose results are already downloaded is destroyed without asking (REQ-014, REQ-092). Listed in docs/business.md Known limitations.

## Rejected ideas
- XTTS-v2, Piper, Chatterbox in 0.1.0 (see D5).
- Stopping instead of destroying rented machines (still bills for disk).
- Automatic switch to cloud when local is slow (REQ-007).
- Multi-user; accounts; online publishing.
- Overlapping speech as out of scope: reversed by the owner's 0.3.0 request (REQ-096..098).
- Automatic destruction of an instance that holds unrecovered results (loses the model; D26, D36, D41).
- Questions only in chat (D19).
- Vast.ai volume and owner's bucket as long-living storage (D46 rejected by the architect's finding; D47 owner: no storage at all).
- Storage left in a cloud account with a write-only key per job (D40, superseded by D47).

## Risks (product)
- R1 Voice quality not proven until listening (owner acceptance).
- R2 Laptop speed unproven.
- R3 Third-party C runtime licence and checkpoint loading [verify].
- R4 Vast.ai details unverified: instance timer, scoped keys, host name, prepaid rules, offer fields and cost API/CLI [verify]; 0.3.0 relies on a timer that destroys the machine at the end of the waiting time (D48, REQ-104) [verify, architect].
- R5 Commercial-use licences of shipped components.
- R6 Legal: consent, platform disclosure, EU AI Act: owner's responsibility.
- R7 Cost overrun from bugs: REQ-010..014, fake-server tests; 0.3.0 adds waiting-time cost (REQ-106, owner accepted).
- R8 Misuse: the model can imitate the owner; backups private (REQ-039). 0.2.0 uploads more of the owner's voice to a third-party machine; 0.3.0 keeps the trained model on that machine until download (REQ-015 warning extended).
- R9 Scope size: 0.3.0 adds three batches: partial delivery must be reported.
- R10 (0.2.0) A finished training is lost if the app stays closed until the run-time limit (D36). 0.3.0 narrows it: lost only when the waiting time ends first (REQ-104); the owner is warned.
- R11 (0.2.0) Longer recordings and detailed presets raise cost; the 6 USD default may block a job (D27, D52); the reservation includes the waiting time.
- R12 Process: Rust and library updates before release may change behaviour; the full gate must pass after them.
- R13 (0.3.0) Three unmaintained libraries flagged by a dependency audit; no known vulnerability and no fix yet. Accepted for 0.3.0 as a technical risk; principal-engineer / architect decide replacement. Not a product REQ.
- R14 (0.3.0) A machine waiting for download keeps billing until the download or the waiting time; the owner accepted this (D47). Results waiting at start-up are listed with time left and cost (REQ-104).
- R15 (0.3.0) Overlap and interruption rendering may sound unnatural; judged by listening only (like R1).
- R16 (0.3.0) Imported recordings of uneven quality or wrong transcripts; the same checks as in-app takes apply (REQ-026, REQ-028).

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- Owner's recordings and scripts: owner's own sentences or public domain only. The emotional takes are acted by the owner himself.
- Speed and cost figures in the plan are estimates until measured.
- Vast.ai exposes offers and billed cost through its API or CLI (to verify live, owner acceptance).
- (0.3.0) The owner accepts that a machine waiting for download keeps billing (D47, D48). The instance can be destroyed by its own timer at the end of the waiting time (assumption, architect to verify live).

## Open questions
- Q3 (0.3.0) answered again: no long-living storage (D47); waiting time asked per job, preset 3 hours (D48). None open.
- Q1 and Q2 answered (D28, D29). 0.2.0 defaults in D20-D27, D30 [MINOR].

## Future work (postponed or for owner acceptance)
- Chatterbox fallback (licence and Italian quality first).
- Per-line emotion tag in the editor (later version): first check whether the upstream model accepts an instruction input; then decide (D29).
- Explicit cut-point mark for interruptions (D42).
- Other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use.
- Replace or accept the three unmaintained dependencies (R13): principal-engineer / architect.
- Owner acceptance after 0.3.0 (live steps, owner approval): one real training downloaded and its machine destroyed at once, one waiting-time expiry (self-destruction), one cloud render downloaded, one import of external recordings, one overlap render listened to, a check that no instance is left.
- Owner acceptance after 0.2.0 (still open): one real training with the new questions, a closed-app catch-up, one cloud render with approval, and a check that no instance is left.
## Status
- 0.1.0 STATUS: 70 REQs implemented (REQ-001..008, 010..016, 020..039, 040..053, 060..065, 070..079, 080..084).
- 0.2.0 STATUS: implemented REQ-014, 023, 027, 084, 085..095 (fake-server tests only). Unused IDs: REQ-009, 017-019, 054-059, 066-069.
- 0.3.0 PLAN: REQ-096..106 added as planned; REQ-012, 015, 039, 081, 090, 092 changed to planned (text changed, D41). Wording "Planned 0.2.0" removed from business docs for built features (business.md Known limitations, business-cloud Rules, business-voices Recording/Training). Q3 answered (D46, later superseded).
- 0.3.0 REFINE 2: no long-living storage (D47); waiting time per job, preset 3 h (D48). REQ-102..106 rewritten in place (still planned, no tests yet, IDs kept); REQ-012, 015, 039, 081, 090, 092 texts aligned; REQ-013 and REQ-011 unchanged. Next free ID: REQ-107.
- 0.3.0 STATUS (fake server and fake storage tests only): implemented REQ-096..106, REQ-015, 039, 081, 090, 092. Owner decisions D51, D52 (built by the principal-engineer before this STATUS, confirmed by the coordinator): REQ-011, 012, 013 implemented with the new wording; REQ-011 default 6 USD. Next free ID: REQ-107.
