# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-33 (11 lines)
- docs/business.md § Requirements — L34-46 (13 lines; REQ-001, 002..008, 107, 120)
- docs/business.md § Key decisions — L47-66 (20 lines; 0.5.0 bullet L61, 0.5.0 readings L62, 0.6.0 bullet L64, 0.6.0 readings L65)
- docs/business.md § Out of scope — L67-79 (13 lines)
- docs/business.md § Delivery phases (from the plan) — L80-92 (13 lines)
- docs/business.md § Known limitations — L93-107 (15 lines; 0.5.0 bullet L104, 0.6.0 bullet L105)
- docs/business.md § Sub-documents — L108-112 (5 lines)
- docs/business-cloud.md § Cloud use and cost safety — L1-4 (4 lines)
- docs/business-cloud.md § Rules — L5-17 (13 lines)
- docs/business-cloud.md § Requirements — L18-57 (40 lines; REQ-010..016, 080..084, 093..095, 102..116, 128..131 implemented; REQ-138..140 implemented 0.6.0)
- docs/business-cloud.md § Known limits — L58-67 (10 lines; 0.6.0 bullet L67)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-3 (3 lines)
- docs/business-voices.md § Recording — L5-19 (15 lines)
- docs/business-voices.md § Recordings made outside the app (0.3.0) — L20-26 (7 lines)
- docs/business-voices.md § Script as a markdown document (0.4.0, 0.5.0) — L27-33 (7 lines; REQ-117, 118)
- docs/business-voices.md § Take cleaning and level (0.6.0) — L34-37 (4 lines; REQ-135..137 implemented 0.6.0)
- docs/business-voices.md § Training — L38-60 (23 lines)
- docs/business-voices.md § Saved voices — L61-68 (8 lines)
- docs/business-voices.md § Consent and privacy — L69-74 (6 lines)
- docs/business-voices.md § Requirements — L75-121 (47 lines; REQ-020..039, 085..092, 099..101, 117..119, 121..127 implemented; REQ-135..137 implemented 0.6.0)
- docs/business-voices.md § Known limits (0.6.0) — L122-126 (5 lines)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Overlaps and interruptions (0.3.0) — L45-53 (9 lines)
- docs/business-editor.md § Actors — L54-61 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L62-75 (14 lines)
- docs/business-editor.md § Disclosure — L76-79 (4 lines)
- docs/business-editor.md § Requirements — L80-118 (39 lines; REQ-040..053, 060..065, 070..079, 096..098, 132..134 implemented)
- docs/business-editor.md § Known limits — L119-122 (4 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan). Read by path when a task needs it.

Line ranges refreshed by hand at the 0.6.0 STATUS (no shell tool in that run, counted with grep); the Documenter or a later owner run refreshes them with `scripts/doc-index.sh`.

## Requirements
- REQ-001 (implemented 0.4.0): native Rust desktop program, no web page (docs/business.md).
- REQ-002..008 (implemented): key storage, settings, dependencies, speed check, model size, speed target, languages (docs/business.md).
- REQ-010..016 (implemented): cloud cost safety, Vast.ai credit (docs/business-cloud.md).
- REQ-020 (implemented 0.5.0): one-sentence recording step; layout REQ-124..127 (docs/business-voices.md).
- REQ-021..039 (implemented): recording, training, saved voices, consent, privacy (docs/business-voices.md). REQ-023 minimum is the basis of the colours in REQ-124, 125.
- REQ-040..053, 060..065, 070..079: main window, formats, popups, actors, encoding, disclosure (docs/business-editor.md).
- REQ-080..092, 096..101 (implemented): cloud rendering, recording to disk, emotion script, etc. (docs/business-voices.md, docs/business-cloud.md).
- REQ-093, 094 (implemented); REQ-095 (implemented 0.5.0): dropdowns from the offers, REQ-130.
- REQ-102..116 (implemented 0.4.0): cloud rules and providers (docs/business-cloud.md).
- REQ-107 (implemented 0.4.0): every function stays in the native window.
- REQ-117, 118 (implemented 0.5.0): markdown script kept, not shown in the recording step; download replaces the open button.
- REQ-119 (implemented 0.4.0): read-back of the markdown script; Q3 wording added in 0.5.0.
- REQ-120 (implemented 0.4.0): launcher.
- REQ-121..127 (implemented 0.5.0): training data folder (121), rename and delete (122), microphone list (123), completion bar (124), style row (125), sentence panel and histogram (126), Record externally (127).
- REQ-128..131 (implemented 0.5.0): training options line (128), speech model and advanced options line (129), dropdowns with best default (130), Check costs (131). docs/business-cloud.md.
- REQ-132 (implemented 0.5.0; wording narrowed by D74): Encode episode GPU options. docs/business-editor.md.
- REQ-133, 134 (implemented 0.5.0): Save text (133); automatic reformat on format change (134). docs/business-editor.md.
- REQ-135..137 (implemented 0.6.0): take cleaning and level by filters (135), raw take kept and cleaning switch (136), problem takes (137). docs/business-voices.md.
- REQ-138..140 (implemented 0.6.0): background offer search on Train a voice model (138), renewal on each Send to a provider with reuse rule and 429 wait (139), provider choice limited to coded integrations (140). docs/business-cloud.md.
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Next free ID: REQ-141.

## Decisions (with reasons)
- D1..D66: see the history (0.1.0-0.4.0 decisions; key ones: D2/D21 no live paid steps; D19 questions in the app; D26/D47/D48/D51 storage and waiting time; D54 native UI; D60-D64 provider risks; D66 no 0.4.0 planned wording left).
- D67 (PM, 0.5.0 PLAN): scope = five parts: (a) training data on disk per voice and rename; (b) recording step redesign and Record externally; (c) training and rental form with dropdowns, best default, Check costs; (d) Save text and automatic reformat; (e) GPU encoding options equal to training. REQ-020, 095, 117, 118 changed to planned because their text changed (D41 precedent).
- D68 (PM, [MINOR]): training data folder = `training-data` in the app data folder, one subfolder per voice name, outside any git project (REQ-093). Path is the architect's choice.
- D69 (PM, [MINOR]): completion bar: red = sentences not in a style with the REQ-023 minimum (30, D30); yellow = styles with the minimum, not complete; green = complete styles. Level meter stays while recording; histogram after a take.
- D70 (PM, [MINOR]): "passes" = training epochs (one checkpoint per epoch, REQ-029). Save text writes the current format; format change keeps turns and overlap/interruption marks only. Unreadable text is not reformatted and the problem is shown (REQ-043).
- D71 (PM, [MINOR]): the markdown script leaves the recording step; downloaded from Record externally. The 0.4.0 "open in markdown application" button is removed.
- D72 (PM, [MINOR]): "best" default (REQ-130) = cheapest offer that fits the speech model and files (D25, REQ-084), owner's previous settings preferred when they still fit.
- D73 (STATUS 0.5.0, accepted, Q1=A): provider fields with no choice are read-only "provider decides"; app-owned fields use fixed lists (REQ-130).
- D74 (STATUS 0.5.0, accepted): the render form shows the rental options (REQ-130) and Check costs only (REQ-132).
- D75 (STATUS 0.5.0, ACCEPTED): voice names follow REQ-051 rules, old names migrated; delete-voice keeps takes as "takes without a voice" (REQ-122).
- D76 (STATUS 0.5.0, ACCEPTED): Check costs is a separate button next to "Show offers and cost" (REQ-131).
- D77 (STATUS 0.5.0): Q3=A: edits to the script file made outside the app count (recording, training labels, import matching); written into REQ-119.
- D78 (PM, 0.6.0 PLAN, [MINOR]): take cleaning uses filters only (owner's request: no machine-learning model). Steps: rumble removal, steady hiss/hum reduction, silence trim, gain to a peak between -3 and -1 dBFS (the owner's "right window"; a default to be tuned after listening, R28). Raw take kept beside the cleaned copy; Settings switch, default on (REQ-136). Applies to recorded and imported takes; older takes not reprocessed in 0.6.0. Problem takes are reported, not changed (REQ-137).
- D79 (PM, 0.6.0 PLAN, [MINOR]): background offer search starts on Train a voice model for providers with a key set (REQ-108 rule kept: no key, no search, no listing). It does not wait for the popup and creates nothing (REQ-010).
- D80 (PM, 0.6.0 PLAN, [MINOR]): renewal on every Send to a provider click, no cache age, no skipping. The last list stays visible marked "updating". A failing provider shows its own error. The provider choice lists only providers with a coded integration (REQ-140); the encoding popup's button label stays "Send to Vast.ai" in 0.6.0 (REQ-070 unchanged), rename later (Future work).
- D81 (PM, 0.6.0 PLAN, [MINOR]): offer searches are read-only API calls. Tests use fakes (REQ-115); live searches on providers other than Vast.ai need the owner's approval, as for rentals.
- D82 (STATUS 0.6.0, engineer's reading, accepted): an offer list is reused without a new search only for the same filter and under 10 minutes old. Supersedes the "no cache age" part of D80; REQ-139 text changed to match.
- D83 (STATUS 0.6.0, accepted): HTTP 429 from a provider is waited for up to 30 s (Retry-After), then the search fails at once with the provider's own error (REQ-139, REQ-140).
- D84 (STATUS 0.6.0, accepted): the cleaning queue is in memory; unfinished cleaning is not resumed after the app closes. New takes are cleaned when queued; older takes only on request (REQ-136). Known limit, not a bug to fix in 0.6.0.
- D85 (STATUS 0.6.0, accepted): a take both clipped and too quiet shows one verdict; clipped or too-quiet takes are reported and still used; a silent take is rejected (REQ-137 text changed to match, D78 unchanged).
- D86 (STATUS 0.6.0, accepted): selected takes use the cleaned copy whenever it exists (REQ-135).

## Rejected ideas
- XTTS-v2, Piper, Chatterbox in 0.1.0 (see D5).
- Stopping instead of destroying rented machines (still bills for disk).
- Automatic switch to cloud when local is slow (REQ-007).
- Multi-user; accounts; online publishing.
- Web page or browser UI in any form (D54).
- One separate file per emotional style for recording (D57).
- Per-sentence tone marks (later work, D57).
- Packet.ai rental without the risk confirmation (D61).
- Keeping the markdown script as a section in the recording step (0.5.0, owner's request).
- AI-based speech enhancement for the takes (0.6.0: owner asked for filters only).

## Risks (product)
- R1 Voice quality not proven until listening (owner acceptance).
- R2 Laptop speed unproven.
- R4 Provider details unverified (Vast.ai live; GPU.ai, Packet.ai, RunPod live, R18). Provider fields with no choice are read-only (D73).
- R7 Cost overrun from bugs; Check costs (REQ-131) is an estimate and the forecast time may be wrong.
- R20, R21, R22, R23 (0.4.0 provider billing and access risks; owner accepted).
- R24 (0.5.0) recording screens changed again; not run on a screen: REQ-020, 124..127 need the owner's screen check.
- R25 (0.5.0) Scope size: five parts in one version. STATUS: all 0.5.0 REQs have a test in the engineer's map; none reported missing.
- R26 (0.5.0) Training data folder: a missing or renamed folder must be detected, not crash (REQ-121, REQ-122).
- R27 (0.5.0) Microphone detection depends on the operating system's reporting (REQ-123); owner checks on his laptop.
- R28 (0.6.0) Filter cleaning may colour or damage the voice (hiss reduction artefacts, lost breaths); the owner judges by listening; the switch (REQ-136) is the fallback.
- R29 (0.6.0) Offer searches run when the popup opens and at each click; provider rate limits or slow answers; the list is marked updating (REQ-139).

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- The owner will create accounts with GPU.ai, Packet.ai and RunPod when he wants to use them.
- Owner's recordings and scripts: owner's own sentences or public domain only.
- Speed and cost figures in the plan are estimates until measured.
- "Passes" means epochs (D70).
- The recording of external files is still done with the owner's own tool; the app only downloads the script and uploads takes.
- Filters only are enough for the owner's professional-microphone takes (0.6.0, to be checked by listening, R28).

## Open questions
- None. 0.6.0 PLAN left no [SEVERE] question open; defaults D78..D81 are [MINOR]. STATUS 0.6.0: readings D82..D86 accepted.

## Future work (postponed or for owner acceptance)
- Chatterbox fallback (licence and Italian quality first).
- Per-line emotion tag in the editor; per-sentence tone in the markdown script (D57).
- Explicit cut-point mark for interruptions (D42).
- Other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use.
- Replace or accept the three unmaintained dependencies (R13).
- Owner acceptance after 0.3.0 and 0.4.0 (live steps): see docs/business.md Known limitations.
- Owner acceptance after 0.5.0: recording screens on the laptop (R24, R27); one training resumed after closing the app (REQ-121); one Check costs estimate compared with the billed amount (REQ-131).
- Owner acceptance after 0.6.0: cleaned takes listened to against the raw ones, target window tuned (R28, REQ-135); one background search live on a provider, with approval (REQ-138, D81).
- Cleaning of takes recorded before 0.6.0 (a button to reprocess them) and a before/after listen in the recording step. STATUS 0.6.0 partial: the cleaning function exists for older takes, but no request control was found in src/ui/record.rs; the engineer to confirm (D84, REQ-136).
- Cleaning queue kept across app restarts (D84; known limit in 0.6.0).
- Audio verdict "no pause to measure the background noise" exists in the code (reported, noise not reduced) but is not in REQ-137; add to the requirement or accept at the owner's review.
- Rename the encoding popup's "Send to Vast.ai" to "Send to a provider" (REQ-070 wording, D80).
- Per-user installer for Linux, macOS and Windows (later version, D63).

## Status
- 0.1.0 STATUS: 70 REQs implemented.
- 0.2.0 STATUS: implemented REQ-014, 023, 027, 084, 085..095 (fake-server tests only).
- 0.3.0 STATUS: implemented REQ-096..106, REQ-015, 039, 081, 090, 092, REQ-011, 012, 013 with the new wording.
- 0.4.0 STATUS: all 0.4.0 REQs implemented (fake-based tests), see D65, D66.
- 0.5.0 STATUS: implemented REQ-020, 095, 117, 118, 121..134 (engineer's list, each with a `// covers:` test). Readings accepted: D73..D76. Not done: none reported; screen and live checks pending (Future work).
- 0.6.0 PLAN: REQ-135..140 added as planned (voices: 135..137; cloud: 138..140). Decisions D78..D81. Next free ID: REQ-141. Changed: docs/business.md, docs/business-voices.md, docs/business-cloud.md. Changed wording of the training step "Send to Vast.ai" (voices doc) to "Send to a provider" (REQ-140).
- 0.6.0 STATUS: implemented REQ-135..140 (engineer's list, each with a `// covers:` test). Changed to implemented in docs/business-voices.md and docs/business-cloud.md; REQ-137 and REQ-139 texts changed to the readings D82..D85. Partial: older-take cleaning on request has no visible control (D84, Future work). Next free ID: REQ-141.
