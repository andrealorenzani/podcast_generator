# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-34 (12 lines; episode generator row L33)
- docs/business.md § Requirements — L35-49 (15 lines; REQ-001..008, 107, 120, 141, 142 implemented 0.6.1)
- docs/business.md § Key decisions — L50-70 (21 lines; 0.6.1 bullet L69, 0.7.0 bullet L70)
- docs/business.md § Out of scope — L72-84 (13 lines)
- docs/business.md § Delivery phases (from the plan) — L85-97 (13 lines)
- docs/business.md § Known limitations — L98-113 (16 lines; 0.6.1 bullet L111)
- docs/business.md § Sub-documents — L114-120 (7 lines; episodes link L119, guides L120)
- docs/business-cloud.md § Cloud use and cost safety — L1-4 (4 lines)
- docs/business-cloud.md § Rules — L5-17 (13 lines)
- docs/business-cloud.md § Requirements — L18-57 (40 lines; REQ-010..016, 080..084, 093..095, 102..116, 128..131 implemented; REQ-138..140 implemented 0.6.0)
- docs/business-cloud.md § Known limits — L58-67 (10 lines; 0.6.0 bullet L67)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-3 (3 lines)
- docs/business-voices.md § Recording — L5-19 (15 lines)
- docs/business-voices.md § Recordings made outside the app (0.3.0) — L20-26 (7 lines)
- docs/business-voices.md § Script as a markdown document (0.4.0, 0.5.0) — L27-33 (7 lines; REQ-117, 118)
- docs/business-voices.md § Take cleaning and level (0.6.0) — L34-37 (4 lines; REQ-135..137 implemented 0.6.0)
- docs/business-voices.md § Training — L38-62 (25 lines; guide link L62)
- docs/business-voices.md § Saved voices — L63-71 (9 lines; portable bullet L70)
- docs/business-voices.md § Consent and privacy — L72-77 (6 lines)
- docs/business-voices.md § Requirements — L78-127 (50 lines; REQ-020..039, 085..092, 099..101, 117..119, 121..127, 135..137 implemented; REQ-146, 147, 148 implemented 0.6.1)
- docs/business-voices.md § Known limits (0.6.0) — L128-132 (5 lines)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Overlaps and interruptions (0.3.0) — L45-53 (9 lines)
- docs/business-editor.md § Emotion tags (0.6.1) — L54-59 (6 lines; REQ-143..145)
- docs/business-editor.md § Actors — L60-67 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L68-81 (14 lines)
- docs/business-editor.md § Disclosure — L82-85 (4 lines)
- docs/business-editor.md § Requirements — L86-128 (43 lines; REQ-040..053, 060..065, 070..079, 096..098, 132..134 implemented except 134; REQ-143, 144, 145, 134 implemented 0.6.1; REQ-157 implemented 0.7.1)
- docs/business-editor.md § Known limits — L129-133 (5 lines; 0.6.1 emotion bullet L133)
- docs/business-episodes.md § Episode generator (0.7.0) — L1-4 (4 lines)
- docs/business-episodes.md § Purpose and users — L5-9 (5 lines)
- docs/business-episodes.md § Inputs — L10-15 (6 lines)
- docs/business-episodes.md § How an episode runs — L16-26 (11 lines)
- docs/business-episodes.md § Requirements — L27-37 (11 lines; REQ-149..156 implemented 0.7.0, limits on 151, 152)
- docs/business-episodes.md § Key decisions (0.7.0) — L38-48 (11 lines; D93..D99, D98 extended, length bound, script check)
- docs/business-episodes.md § Out of scope (0.7.0) — L50-57 (8 lines)
- docs/business-episodes.md § Risks and known limitations — L58-64 (7 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan). Read by path when a task needs it.

Line ranges refreshed by hand at the 0.7.0 PLAN (counted with grep and Read); the Documenter or a later owner run refreshes them with `scripts/doc-index.sh`.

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
- REQ-133 (implemented 0.5.0): Save text. REQ-134 (implemented 0.6.1, D90; was implemented 0.5.0): automatic reformat on format change, now also keeping emotion marks.
- REQ-135..137 (implemented 0.6.0): take cleaning and level by filters (135), raw take kept and cleaning switch (136), problem takes (137). docs/business-voices.md.
- REQ-138..140 (implemented 0.6.0): background offer search on Train a voice model (138), renewal on each Send to a provider with reuse rule and 429 wait (139), provider choice limited to coded integrations (140). docs/business-cloud.md.
- REQ-141, 142 (implemented 0.6.1): README table of contents (141); README Usage links to docs/script-guide.md (142). docs/business.md.
- REQ-143, 144 (implemented 0.6.1): emotion tags in the script (143), their rendering (144; limit: text-described voices do not change audio yet, R30). REQ-145 (implemented 0.6.1): AI-generated script section of the script guide. docs/business-editor.md.
- REQ-146, 147 (implemented 0.6.1): portable voice folder incl. per-style reference clips (146), owner-only folder and no encryption (147). REQ-148 (implemented 0.6.1): training material guide. docs/business-voices.md.
- REQ-149..156 (implemented 0.7.0): episode generator inputs (149), actors and host (150), separate contexts (151, limit: assertions on command and actor files only, ADR-090), personal web searches with topic-only queries (152, same limit), one sentence per turn through the documenter (153), length and closing (154), saved script (155), private folder (156). docs/business-episodes.md. Live run not verified (owner's acceptance).
- REQ-157 (implemented 0.7.1): standard edit actions in the episode text editor (cut, copy, paste, select all, delete, undo, redo; shortcuts and right-click menu). docs/business-editor.md.
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Next free ID: REQ-158.

## Decisions (with reasons)
- D1..D66: see the history (0.1.0-0.4.0 decisions; key ones: D2/D21 no live paid steps; D19 questions in the app; D26/D47/D48/D51 storage and waiting time; D54 native UI; D60-D64 provider risks; D66 no 0.4.0 planned wording left).
- D67..D77: 0.5.0 scope and readings (voice folder, completion bar, best default, markdown script, Q3). Full text in docs/business-*.md Key decisions.
- D78..D86: 0.6.0 take cleaning (filters only, D78), background offer search (D79-D83), in-memory cleaning queue (D84), verdicts (D85), cleaned copy used (D86).
- D87 (PM, 0.6.1 PLAN, [MINOR]): emotion tags are the eleven emotional style names of REQ-086 (neutral, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing). A turn without a tag renders as before. The tag applies to both actor kinds. Its audible effect is judged by listening (R30). An unknown tag in brackets is an error in all formats (REQ-043).
- D88 (PM, 0.6.1 PLAN, [MINOR]): "secure location" = the app's voice folder with owner-only permissions (0700 folder, 0600 files). No encryption in 0.6.1; encryption or a separate key is a later choice if the owner asks. "Reusable outside the app" = a plain folder (model files, reference clip, settings, pinned versions, a text note on how to load), with no dependency on app settings. The architect chooses the model file format.
- D89 (PM, 0.6.1 PLAN, [MINOR]): the two guides are human docs in docs/ (script-guide.md, training-guide.md), written by the Documenter from REQ-142, 145 and 148. They are not business sub-documents. Their requirements carry `covers:` tests (STATUS).
- D90 (PM, 0.6.1 PLAN, [MINOR]): REQ-134 changed to planned because its text now includes the emotion marks (D41 precedent). Implemented again at 0.6.1 STATUS.
- D91 (PM, 0.6.1 PLAN, [MINOR]): the README table of contents lists the `##` chapters of the README; the Documenter keeps it current (REQ-141).
- D92 (PM, 0.6.1 STATUS, [MINOR]): text-described voices with a tag: the audio does not change yet (clone of the preview clip). Stated as a limit in REQ-144 and docs/business-editor.md Known limits, not as done. Owner acceptance by listening (R30) stays open.
- D93 (PM, 0.7.0 PLAN, [MINOR]): the episode generator is an owner's tool, not a feature of the desktop program; the app is unchanged in 0.7.0. Output is a script file only; no audio. Reason: the stated final purpose is a script for the app.
- D94 (PM, 0.7.0 PLAN, [MINOR]): the host is the first actor named in the request (the request says "the first is the host").
- D95 (PM, 0.7.0 PLAN, [MINOR]): length estimate 130 words per minute of speech, tolerance 10%; the rate is a default the owner may tune. Real length is known only after encoding.
- D96 (PM, 0.7.0 PLAN, [MINOR]): language Italian or English (REQ-008); the prompt sets it; default is the prompt's language; another language is refused (REQ-149).
- D97 (PM, 0.7.0 PLAN, [MINOR]): actors run on the cheapest model available to the command; no cost cap in 0.7.0; owner watches cost (R33).
- D100 (PM, 0.7.1 PLAN, [MINOR]): "any common action on text" = cut, copy, paste, select all, delete, undo, redo, with the usual shortcuts and a right-click menu with the same actions (REQ-157). Default chosen because the owner's words are open; the owner may name other actions at review.
- D101 (PM, 0.7.1 PLAN, [MINOR]): pasted text is plain text. Pasting does not add formatting; the format detection, underlining and autosave treat it as typed text.
- D98 (PM, 0.7.0 PLAN, [MINOR]; extended 0.7.0 STATUS): the script is plain text (`Name:` lines) whatever format the prompt names; the owner converts it in the app.
- D99 (PM, 0.7.0 PLAN, [MINOR]): the discussion record is kept beside the episode file as a tab-separated file. Resume after a crash is not in 0.7.0 (future work).
- 0.7.0 STATUS (engineer's deviations, [MINOR]): length accepted 1..180 minutes (sanity bound, owner may change); helper script check stricter than the app (unknown actor refused, any square bracket refused); helper accepts an `overlap` kind.
- Privacy (0.7.0, part of REQ-152, REQ-156): personal details from actor files go only into the agents' own prompts; web queries carry topic terms only.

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
- Encrypting the voice folder in 0.6.1 (D88; owner asked for "secure", the default is owner-only permissions).
- Rendering audio from the episode generator (0.7.0: the app renders; D93).
- Rich text formatting (bold, colours) in the episode editor (0.7.1: the text is plain; the format is set by the turn syntax, D101).
- Drag and drop of text into the editor (0.7.1, [MINOR] default: not in scope; copy and paste cover the need).

## Risks (product)
- R1 Voice quality not proven until listening (owner acceptance).
- R2 Laptop speed unproven.
- R4 Provider details unverified (Vast.ai live; GPU.ai, Packet.ai, RunPod live, R18). Provider fields with no choice are read-only (D73).
- R7 Cost overrun from bugs; Check costs (REQ-131) is an estimate and the forecast time may be wrong.
- R20, R21, R22, R23 (0.4.0 provider billing and access risks; owner accepted).
- R24 (0.5.0) recording screens changed again; REQ-020, 124..127 need the owner's screen check.
- R25 (0.5.0) Scope size: five parts in one version. STATUS: all 0.5.0 REQs have a test.
- R26 (0.5.0) Training data folder: a missing or renamed folder must be detected, not crash (REQ-121, REQ-122).
- R27 (0.5.0) Microphone detection depends on the operating system's reporting (REQ-123).
- R28 (0.6.0) Filter cleaning may colour or damage the voice; the owner judges by listening; the switch (REQ-136) is the fallback.
- R29 (0.6.0) Offer searches: provider rate limits or slow answers; the list is marked updating (REQ-139).
- R30 (0.6.1) Emotion tags may have little audible effect, or an unwanted one, depending on the voice model; judged by listening (REQ-144). Fallback: keep the tags as recorded styles only, owner's decision.
- R31 (0.6.1) "Secure" may be meant as encryption; the owner may reject D88 at review.
- R32 (0.7.0) Long episodes fill the context of the long-lived actors; the episode length may need a cap after measurement.
- R33 (0.7.0) Cost per episode unmeasured (many long-lived actors and web searches); no cap in 0.7.0 (D97).
- R34 (0.7.0) Discussion quality and factual accuracy judged by the owner reading the script; web results may be wrong or old.
- R35 (0.7.0) Test coverage: the generator is a command outside the Rust code; each implemented REQ-149..156 needs a `covers:` test or an accepted check (architect and engineer to decide). Owner acceptance by a live run.

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- The owner will create accounts with GPU.ai, Packet.ai and RunPod when he wants to use them.
- Owner's recordings and scripts: owner's own sentences or public domain only.
- Speed and cost figures in the plan are estimates until measured.
- "Passes" means epochs (D70).
- The recording of external files is still done with the owner's own tool; the app only downloads the script and uploads takes.
- Filters only are enough for the owner's professional-microphone takes (0.6.0, to be checked by listening, R28).
- 0.6.1: the voice model can render a requested emotional style per turn (not verified; R30).
- 0.7.0: the owner's actor files exist in `podcast_secret_files/` with a host and at least one other actor; the owner runs the generator on his own laptop only.

## Open questions
- None [SEVERE]. 0.6.1 PLAN took defaults D87..D91 ([MINOR]); for the owner's review: D88 (encryption) and R30.
- 0.7.0 PLAN took defaults D93..D99 ([MINOR]) for: words per minute (D95), language (D96), cheapest model and no cost cap (D97), default format (D98). The owner may change any of them at review.
- 0.7.1 PLAN took defaults D100, D101 ([MINOR]): the standard edit actions and the right-click menu; plain-text paste. No [SEVERE] question. Owner check: paste and copy work on his laptop (open, after 0.7.1 STATUS; roadmap item).

## Future work (postponed or for owner acceptance)
- Chatterbox fallback (licence and Italian quality first).
- Per-sentence tone in the markdown script (D57); explicit cut-point mark for interruptions (D42).
- Other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use.
- Replace or accept the three unmaintained dependencies (R13).
- Owner acceptance after 0.3.0 and 0.4.0 (live steps): see docs/business.md Known limitations.
- Owner acceptance after 0.5.0: recording screens on the laptop (R24, R27); one training resumed after closing the app (REQ-121); one Check costs estimate compared with the billed amount (REQ-131).
- Owner acceptance after 0.6.0: cleaned takes listened to against the raw ones (R28, REQ-135); one background search live on a provider, with approval (REQ-138, D81).
- Cleaning of takes recorded before 0.6.0 (a button to reprocess them): no request control in the recording step (D84, REQ-136).
- Cleaning queue kept across app restarts (D84).
- Audio verdict "no pause to measure the background noise" is not in REQ-137; add or accept at review.
- Rename the encoding popup's "Send to Vast.ai" to "Send to a provider" (REQ-070 wording, D80).
- Per-user installer for Linux, macOS and Windows (later version, D63).
- 0.6.1 owner acceptance: emotion tags listened to (R30); the portable folder loaded outside the app (REQ-146); emotion tags for text-described voices (REQ-144 limit, a later version, D92).
- 0.7.0 later work: resume an unfinished episode (D99); a cost cap and a length cap (R32, R33); tune the words-per-minute rate after the first real episodes (D95); episode audio rendering is already in the app (no new work).

## Status
- 0.1.0 STATUS: 70 REQs implemented.
- 0.2.0 STATUS: implemented REQ-014, 023, 027, 084, 085..095 (fake-server tests only).
- 0.3.0 STATUS: implemented REQ-096..106, REQ-015, 039, 081, 090, 092, REQ-011, 012, 013 with the new wording.
- 0.4.0 STATUS: all 0.4.0 REQs implemented (fake-based tests), see D65, D66.
- 0.5.0 STATUS: implemented REQ-020, 095, 117, 118, 121..134 (each with a `// covers:` test). Readings accepted: D73..D76.
- 0.6.0 STATUS: implemented REQ-135..140 (each with a `// covers:` test). Readings D82..D86. Partial: older-take cleaning on request has no visible control (D84).
- 0.6.1 STATUS: implemented REQ-134, 141..148 (each with a `// covers:` test; guides tested in tests/guides.rs and src/text/tests.rs). REQ-144 limit stated, not claimed done for text-described voices (R30, ADR-083 in architecture). D92 stands.
- 0.6.1 PLAN: REQ-141..148 planned; REQ-134 back to planned (D90). Decisions D87..D91 ([MINOR]).
- 0.7.0 PLAN: REQ-149..156 planned (docs/business-episodes.md); decisions D93..D99 ([MINOR]); risks R32..R35. Next free ID: REQ-157. Changed: docs/business.md, docs/business-episodes.md (new), ai-docs/business.md.
- 0.7.1 PLAN: REQ-157 planned (docs/business-editor.md); decisions D100, D101 ([MINOR]). Next free ID: REQ-158. Changed: docs/business-editor.md, ai-docs/business.md.
- 0.7.0 STATUS: implemented REQ-149..156 (tests/episodes.rs; 151 and 152 checked by assertions on command and actor files, ADR-090; live run not verified). D98 extended; length 1..180; tab-separated record. Changed: docs/business-episodes.md, docs/business.md, ai-docs/business.md.
- 0.7.1 STATUS: implemented REQ-157 (each `covers: REQ-157` test in src/ui/tests.rs and src/ui/edit_actions.rs, reported by the engineer). Marked in docs/business-editor.md. Engineer's deviations, accepted as [MINOR]: BSL-1.0 licence allowed in deny.toml (two Windows-only clipboard libraries); the app restores the selection when the right-click menu is used; Cut, Copy and Delete greyed out with nothing selected (D100). Owner check on the laptop (copy, paste, shortcuts) still open. Changed: docs/business-editor.md, ai-docs/business.md.
