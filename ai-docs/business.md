# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-33 (11 lines)
- docs/business.md § Requirements — L34-44 (11 lines; REQ-001..008)
- docs/business.md § Key decisions — L45-58 (14 lines; 0.2.0 line at L57)
- docs/business.md § Out of scope for 0.1.0 — L59-67 (9 lines)
- docs/business.md § Delivery phases (from the plan) — L68-80 (13 lines)
- docs/business.md § Known limitations (expected for 0.1.0) — L81-89 (9 lines; 0.2.0 items L87-88)
- docs/business.md § Sub-documents — L90-94 (5 lines)
- docs/business-cloud.md § Cloud use and cost safety — L1-4 (4 lines)
- docs/business-cloud.md § Rules — L5-15 (11 lines; 0.2.0 bullets L13-14)
- docs/business-cloud.md § Requirements — L16-33 (18 lines; REQ-010..016, REQ-080..084, REQ-093..095 planned 0.2.0)
- docs/business-cloud.md § Known limits — L34-37 (4 lines)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-4 (4 lines)
- docs/business-voices.md § Recording — L5-19 (15 lines; 0.2.0 bullets L16-18, minimum bullet L11)
- docs/business-voices.md § Training — L20-40 (21 lines; 0.2.0 questions L37, catch-up L39)
- docs/business-voices.md § Saved voices — L41-48 (8 lines)
- docs/business-voices.md § Consent and privacy — L49-54 (6 lines)
- docs/business-voices.md § Requirements — L55-84 (30 lines; REQ-020..039, REQ-085..092 planned)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Actors — L45-52 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L53-66 (14 lines)
- docs/business-editor.md § Disclosure — L67-70 (4 lines)
- docs/business-editor.md § Requirements — L71-103 (33 lines; REQ-040..053, REQ-060..065, REQ-070..079)
- docs/business-editor.md § Known limits — L104-107 (4 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan: models, Vast.ai API, formats, pipeline, verify list). Read by path when a task needs it.

Line ranges above were set by hand at the 0.2.0 PLAN (no shell available); refresh with `scripts/doc-index.sh` when a shell is available.

## Requirements
- REQ-001..008 (implemented): local app, key storage, settings, dependencies, speed check, model size, speed target, languages (docs/business.md).
- REQ-010..016 (implemented; REQ-012 wording extended with kept machines, 0.2.0): cost safety, Vast.ai credit (docs/business-cloud.md).
- REQ-020..039 (implemented; REQ-023, REQ-027 implemented 0.2.0): recording, training, saved voices, consent, privacy (docs/business-voices.md).
- REQ-040..053, REQ-060..065, REQ-070..079: main window, formats, popups, actors, encoding and disclosure (docs/business-editor.md).
- REQ-080..095 (implemented 0.2.0; REQ-084 cheapest-fitting preselected, REQ-085..092 voices, REQ-093..095 cloud): cloud rendering, recording to disk, emotion script, no total length limit, upload check, training questions, offers, catch-up (docs/business-voices.md, docs/business-cloud.md).
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Next free ID: REQ-096.
- 0.2.0 STATUS: all of REQ-014, 023, 027, 084..095 implemented with fake-server tests only (no live Vast.ai rental). Edits were made with Edit (no shell available to the PM in this development); doc-replace.sh not run; line counts unchanged, so the index above is still valid.

## Decisions (with reasons)
- D1..D16: see the 0.1.0 decisions kept in docs/business.md (scope, live paid steps not run by agents (D2), local first (D3), Qwen3-TTS (D4), Chatterbox not built (D5), speed bound (D6), cost defaults (D7), key storage (D8), consent (D9), disclosure (D10), platform (D11), single user (D12), actor names (D13), disk 35 GB (D14), cheapest offer (D15, superseded by D25), acceptance by tests (D16)).
- D17 A REQ is implemented when its automatable part has a fake-based test (0.1.0 STATUS).
- D18 0.2.0 scope = owner's request: (a) recording to disk, emotion script, no recording length limit, upload check (REQ-085..089, REQ-023); (b) training questions, offers with GPU/memory/disk/price, catch-up, idle machines (REQ-090..092, REQ-014, REQ-027); (c) key off the project (REQ-093); (d) cost read from Vast.ai (REQ-094); (e) selectable cloud rendering options (REQ-095, replaces REQ-084 cheapest-only). Reason: owner's explicit list.
- D19 Questions for the owner are asked in the app, at the moment of each training choice (REQ-090), not in chat. Reason: owner's request ("ask the user all the possible questions for the training").
- D20 Rust latest stable and library updates before the release: a development-process rule for principal-engineer and architect, not a product REQ. Reason: owner's request; not testable as a feature. [MINOR]
- D21 No real Vast.ai rental and no money spent during development: fake server tests only (extends D2). Reason: owner's instruction for this development.
- D22 Emotional styles default: neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing; each with its own sentences in IT and EN; minimum 2 minutes per style per language, on top of the overall minimum (30 min IT, 20 min EN). [MINOR: owner said "different emotions", no list given.]
- D23 Recording length has no maximum (REQ-087); the minimum targets remain as guidance (REQ-023). Reason: owner's "don't worry about long recordings".
- D24 Training detail presets quick / standard / detailed / maximum, default standard; the exact epochs and training parameters are chosen by the architect and their time/cost effect is shown to the owner. [MINOR]
- D25 Cloud rendering: cheapest offer that fits the model is preselected; any offer shown can be chosen (REQ-095). Reason: owner's request that all settings are selectable; keeps the cost-first default of D15.
- D26 Idle and finished machines: the app flags idle machines and asks before destroying; it never destroys an instance holding unrecovered results without the owner's confirmation; a finished instance stays until downloaded or its run-time limit (REQ-013). Reason: owner wants no wasted money and no lost model; the two conflict only at the run-time limit, which is warned. [MINOR]
- D27 Cost limit defaults unchanged (0.60 USD/h, 6 h, 5 USD per job); longer recordings may raise cost, owner edits in Settings. [MINOR]
- D28 (owner answer Q1, "Chosen at training"): the base model size (1.7B or 0.6B) is picked only at training; cloud render uses the voice's own pinned size and cannot switch it. Changed REQ-084 (cheapest fitting offer for the voice's model) and REQ-095 (model size removed from render/training choices; stated as training-only). Reason: a voice is trained for one base model; training cost must not double. Supersedes the model-size part of D25 wording only; D25 offer choice unchanged.
- D29 (owner answer Q2, "Emotion tags later"): 0.2.0 records the emotion styles as training material only; no per-line emotion tag in the editor. A per-line tag is checked later (upstream instruction input must be verified) and possibly added in a later version. Changed REQ-086 (no control in 0.2.0). Not a 0.2.0 REQ; listed as future work. Reason: owner's answer; the upstream model is not verified to take an instruction.
- D31 (STATUS 0.2.0, owner's deviations, accepted): each take is capped at 60 s; the total recording length is not limited (REQ-023, REQ-087, business-voices Recording). Reason: owner's acceptance of the implemented cap.
- D32 (owner): the completeness check (REQ-088) also applies before the trial run; the trial run is optional before a full training (REQ-090).
- D33 (owner): batch size and learning rate are advanced training questions (REQ-090).
- D34 (owner): catch-up (REQ-092) covers cloud rendering as well as training.
- D35 (owner): the app refuses a data folder inside a git project (REQ-093).
- D36 (owner, rented machine rule): when results cannot be downloaded the machine is kept and keeps billing until the owner retries the download or confirms destroying it, or until its maximum run time (REQ-012, REQ-013). A machine the owner chose to keep after download (REQ-090, destroy-after-download off) is kept until its run-time limit or the owner's destroy. Supersedes D26 for the download-failure case; D26 still holds for the rest.
- D30 (architect, via owner): the emotion script ships at least 30 original or public-domain sentences per style and language (11 styles x IT, EN = 660 sentences minimum), built into the app (the owner may edit them). Changed REQ-086 and the voices paragraph. Reason: the owner's sentence-source rule plus the architect's minimum for the readiness check. [MINOR: the 30 figure is the architect's estimate, about 2 minutes per style.]

## Rejected ideas
- XTTS-v2, Piper, Chatterbox in 0.1.0 (see D5).
- Stopping instead of destroying rented machines (still bills for disk).
- Automatic switch to cloud when local is slow (REQ-007).
- Overlapping speech; multi-user; accounts; online publishing.
- Automatic destruction of an instance that holds unrecovered results (loses the model; see D26).
- Questions only in chat (D19).

## Risks (product)
- R1 Voice quality not proven until listening (owner acceptance).
- R2 Laptop speed unproven.
- R3 Third-party C runtime licence and checkpoint loading [verify].
- R4 Vast.ai details unverified: instance timer, scoped keys, host name, prepaid rules, and (0.2.0) offer fields (GPU memory, disk, reliability) and the cost API/CLI [verify].
- R5 Commercial-use licences of shipped components.
- R6 Legal: consent, platform disclosure, EU AI Act: owner's responsibility.
- R7 Cost overrun from bugs: REQ-010..014, fake-server tests.
- R8 Misuse: the model can imitate the owner; backups private (REQ-039). 0.2.0 uploads more of the owner's voice to a third-party machine (REQ-015 warning applies).
- R9 Scope size: 0.1.0 large; 0.2.0 adds a training and cloud-options batch: partial delivery must be reported.
- R10 (0.2.0) A finished training is lost if the app stays closed until the run-time limit (D26, D36); warned, not prevented. Kept machines keep billing (D36).
- R11 (0.2.0) Longer recordings and detailed presets raise cost; the 5 USD default may block a job (D27).
- R12 (0.2.0) Process: Rust and library updates before release may change behaviour; the full gate must pass after them.

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- Owner's recordings and scripts: owner's own sentences or public domain only. The emotional takes are acted by the owner himself.
- Speed and cost figures in the plan are estimates until measured.
- Vast.ai exposes offers and billed cost through its API or CLI (to verify live, owner acceptance).

## Open questions
- None [SEVERE]. Q1 and Q2 answered (D28, D29). 0.2.0 defaults are in D20-D27, D30 [MINOR].

## Future work (postponed or for owner acceptance)
- Chatterbox fallback (licence and Italian quality first).
- Per-line emotion tag in the editor (later version): first check whether the upstream model accepts an instruction input; then decide (owner's answer Q2, D29).
- Overlapping speech; other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use.
- Owner acceptance after 0.2.0: one real training with the new questions, a closed-app catch-up, one cloud render with approval, and a check that no instance is left (live steps, owner approval).

## Status
- 0.1.0 STATUS: 70 REQs implemented (REQ-001..008, 010..016, 020..039, 040..053, 060..065, 070..079, 080..084).
- 0.2.0 PLAN: REQ-085..095 added as planned; REQ-014, 023, 027, 084 changed to planned (text changed). Unused IDs: REQ-009, 017-019, 054-059, 066-069.
- 0.2.0 REFINE: Q1 and Q2 answered; REQ-084, 086, 095 text changed (D28-D30).
- 0.2.0 STATUS: implemented REQ-014, 023, 027, 084, 085..095 (fake-server tests only). Text changed for REQ-012 (kept machines, D36), REQ-023, 087 (60 s take cap, D31), 088 (trial-run check, D32), 090 (trial optional, advanced questions, keep-after-download, D32-D33, D36), 092 (cloud rendering catch-up, D34), 093 (git-project refusal, D35). Not built: none. Future work: unchanged list plus live-service checks.
