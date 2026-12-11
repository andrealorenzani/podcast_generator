# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-33 (11 lines; 0.4.0 native UI and providers in table)
- docs/business.md § Requirements — L34-46 (13 lines; REQ-001, 107, 120 implemented 0.4.0)
- docs/business.md § Key decisions — L47-62 (16 lines; 0.3.0 bullet, 0.4.0 bullet)
- docs/business.md § Out of scope — L63-75 (13 lines; 0.4.0 items)
- docs/business.md § Delivery phases (from the plan) — L76-88 (13 lines)
- docs/business.md § Known limitations — L89-101 (13 lines; 0.4.0 lines L99-100)
- docs/business.md § Sub-documents — L102-106 (5 lines)
- docs/business-cloud.md § Cloud use and cost safety — L1-3 (3 lines)
- docs/business-cloud.md § Rules — L5-16 (12 lines; 0.4.0 bullet L16)
- docs/business-cloud.md § Requirements — L18-49 (32 lines; REQ-010..016, 080..084, 093..095, 102..116 implemented, 108..116 in 0.4.0)
- docs/business-cloud.md § Known limits — L50-57 (8 lines; 0.4.0 lines L56-57)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-3 (3 lines)
- docs/business-voices.md § Recording — L5-19 (15 lines; emotion script L17 built)
- docs/business-voices.md § Recordings made outside the app (0.3.0) — L20-26 (7 lines)
- docs/business-voices.md § Script as a markdown document (0.4.0) — L27-33 (7 lines; answer to owner's question)
- docs/business-voices.md § Training — L34-56 (23 lines; catch-up step in this section)
- docs/business-voices.md § Saved voices — L57-64 (8 lines)
- docs/business-voices.md § Consent and privacy — L65-70 (6 lines)
- docs/business-voices.md § Requirements — L71-106 (36 lines; REQ-020..039, 085..092, 099..101 implemented; REQ-117..119 implemented 0.4.0)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Overlaps and interruptions (0.3.0) — L45-53 (9 lines)
- docs/business-editor.md § Actors — L54-61 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L62-75 (14 lines)
- docs/business-editor.md § Disclosure — L76-79 (4 lines)
- docs/business-editor.md § Requirements — L80-115 (36 lines; REQ-040..053, 060..065, 070..079, 096..098 implemented)
- docs/business-editor.md § Known limits — L116-119 (4 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan: models, Vast.ai API, formats, pipeline, verify list). Read by path when a task needs it.

Line ranges refreshed by hand at the 0.4.0 STATUS (no shell tool in that run; the human docs' line counts did not change at STATUS); the Documenter or a later owner run refreshes them with `scripts/doc-index.sh`.

## Requirements
- REQ-001 (implemented 0.4.0; was a web page in 0.1.0-0.3.0): native Rust desktop program, no web page, no browser, no local server (docs/business.md).
- REQ-002..008 (implemented): key storage, settings, dependencies, speed check, model size, speed target, languages (docs/business.md).
- REQ-010..016 (cloud; implemented): cost safety, Vast.ai credit (docs/business-cloud.md).
- REQ-020..039 (implemented): recording, training, saved voices, consent, privacy (docs/business-voices.md).
- REQ-040..053, REQ-060..065, REQ-070..079: main window, formats, popups, actors, encoding and disclosure (docs/business-editor.md).
- REQ-080..095 (implemented): cloud rendering, recording to disk, emotion script, no total length limit, upload check, training questions, offers, catch-up (docs/business-voices.md, docs/business-cloud.md).
- REQ-096..098 (implemented 0.3.0): overlaps and interruptions.
- REQ-099..101 (implemented 0.3.0): recordings made outside the app.
- REQ-102..106 (implemented 0.3.0): no long-living storage; download and destroy; waiting time; no owner key on the machine; waiting-time cost.
- REQ-107 (implemented 0.4.0): every function of the app stays available in the native window.
- REQ-108..116 (implemented 0.4.0): GPU providers GPU.ai, Packet.ai, RunPod beside Vast.ai. REQ-111 has the GPU.ai single-deadline exception (D60); REQ-112 requires the owner's risk confirmation at each rental for Packet.ai and RunPod (D61, D62). docs/business-cloud.md.
- REQ-117..119 (implemented 0.4.0): recording script as one markdown document. docs/business-voices.md.
- REQ-120 (implemented 0.4.0): launcher; Linux desktop entry written by the app; macOS bundle and Windows shortcut built by CI, not tested; no installer (D63). docs/business.md.
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Next free ID: REQ-121.
- 0.2.0 STATUS (kept): all of REQ-014, 023, 027, 084..095 implemented with fake-server tests only (no live Vast.ai rental).

## Decisions (with reasons)
- D1..D16: see the 0.1.0 decisions kept in docs/business.md history (scope, live paid steps not run by agents (D2), local first (D3), Qwen3-TTS (D4), Chatterbox not built (D5), speed bound (D6), cost defaults (D7), key storage (D8), consent (D9), disclosure (D10), platform (D11), single user (D12), actor names (D13), disk 35 GB (D14), cheapest offer (D15, superseded by D25), acceptance by tests (D16)).
- D17 A REQ is implemented when its automatable part has a fake-based test (0.1.0 STATUS).
- D18 0.2.0 scope = owner's request (recording to disk, emotion script, upload check, training questions, offers, catch-up, key off project, cost from Vast.ai, selectable options).
- D19 Questions for the owner are asked in the app, at the moment of each training choice (REQ-090), not in chat.
- D20 Rust latest stable and library updates before the release: a development-process rule, not a product REQ. [MINOR]
- D21 No real Vast.ai rental, no paid storage and no money spent during development: fake server and fake storage tests only (extends D2). Extended to the new providers by REQ-115 (0.4.0).
- D22 Emotional styles default: neutral narration, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing; each with its own sentences in IT and EN; minimum 2 minutes per style per language, on top of the overall minimum (30 min IT, 20 min EN). [MINOR]
- D23 Recording length has no maximum (REQ-087); the minimum targets remain as guidance (REQ-023).
- D24 Training detail presets quick / standard / detailed / maximum, default standard; exact parameters chosen by the architect, time/cost effect shown to the owner. [MINOR]
- D25 Cloud rendering: cheapest offer that fits the model is preselected; any offer shown can be chosen (REQ-095). 0.4.0: the cheapest fitting offer of all configured providers (REQ-109).
- D26 Idle and finished machines: flagged; asked before destroying; never destroyed silently with unrecovered results. Partly superseded by D41.
- D27 Cost limit defaults 0.60 USD/h and 6 h unchanged; the 5 USD per job default is superseded by D52. [MINOR]
- D28 (owner Q1, 0.2.0): base model size chosen only at training; cloud render uses the voice's own pinned size.
- D29 (owner Q2, 0.2.0): emotions are training material only; no per-line emotion tag. Still true in 0.4.0.
- D30 (architect, via owner): at least 30 sentences per style and language (660 minimum). [MINOR]
- D31 (0.2.0 STATUS, owner accepted): each take capped at 60 s; total recording length not limited.
- D32 (owner): completeness check (REQ-088) also before the trial run; trial run optional (REQ-090).
- D33 (owner): batch size and learning rate are advanced training questions (REQ-090).
- D34 (owner): catch-up (REQ-092) covers cloud rendering as well as training.
- D35 (owner): the app refuses a data folder inside a git project (REQ-093).
- D36 (0.2.0, owner): superseded for finished machines by D51 and D48.
- D37..D40 (SUPERSEDED by D47): storage choices; no storage now.
- D41 (PM, 0.3.0): changed REQ-012, 015, 039, 081, 090, 092 to (planned) because their text changes; reason: owner's request.
- D42 (PM, 0.3.0): overlap and interruption defaults: marked turn starts at the middle of the previous turn's audio; overlap lowers the previous voice by 6 dB while both play; interruption stops the previous voice with a ~20 ms fade. [MINOR]
- D43 (PM, 0.3.0): recordings made outside the app are matched by transcript (REQ-028); unmatched files listed; files over 15 s cut at pauses; missing-material list exportable. [MINOR]
- D44 (PM, 0.3.0): fixes from the owner's list handled by others.
- D45 (PM, 0.3.0): version 0.3.0 scope = owner's three product requests plus non-product fixes (D44).
- D46 (SUPERSEDED by D47): Vast.ai's own storage rejected (volume tied to one host).
- D47 (owner, 0.3.0 REFINE 2): no long-living cloud storage at all. The rented machine stays alive until the result is downloaded and verified on the laptop, then destroyed at once. Owner accepts the billing risk. Rewrote REQ-102..106.
- D48 (owner, 0.3.0): a finished machine waits for the download for a waiting time asked per rented job, preset 3 hours; then it destroys itself and its results are lost (REQ-104).
- D49 (PM, 0.3.0): the app downloads as soon as a job finishes and the laptop runs; the waiting time matters only when the laptop is off (catch-up at next start, REQ-092). [MINOR]
- D50 (PM, 0.3.0): waiting-time cost estimated with the rental and counts toward the spending limit (REQ-106, REQ-011). No maximum for the waiting time. [MINOR]
- D51 (owner, 0.3.0 after build): a finished machine always waits the full waiting time, even past the maximum run time; the maximum run time bounds only an unfinished job (REQ-011, REQ-012, REQ-013).
- D52 (owner, 0.3.0 after build): default spending limit 6 USD per job; reservation = price per hour times (maximum run time + waiting time); a rental over the limit is blocked (REQ-011, REQ-106).
- D53 (owner, 0.3.0, accepted deviations, not to be fixed): (a) overlap lowers the earlier voice only while both voices are heard (REQ-097); (b) a long imported file is cut at its longest pauses (REQ-100); (c) at start-up a machine whose results are already downloaded is destroyed without asking (REQ-014, REQ-092).
- D54 (PM, 0.4.0 PLAN, owner's correction): the user interface is native Rust, not a web page. REQ-001 changed to planned; REQ-107 keeps every function.
- D55 (PM, 0.4.0 PLAN, owner's request): GPU.ai, Packet.ai and RunPod are added as providers, each with its own key, used only when the key is set, chosen by the owner per rental. REQ-108..115 apply the same rules to every provider; the differences are named in REQ-111 and REQ-112. [MINOR on the merged offers list: REQ-109.]
- D56 (PM, 0.4.0 PLAN, [MINOR]; wording fixed at REFINE): a provider without the destroy timer, the cost reading or a verified exit termination is not refused; the rental screen names what is missing and the owner confirms the risk at each rental (REQ-112), as REQ-013 already does for Vast.ai.
- D57 (PM, 0.4.0 PLAN, owner's question answered): the recording script can be one markdown document. Each emotional style is a `#` heading with the tone instruction; sentences are list items; the app groups by heading (REQ-117, REQ-119). Per-sentence tone is not in 0.4.0. Read-back of edits (REQ-119) is [MINOR]: the owner may decide it is generated-only.
- D58 (PM, 0.4.0 PLAN, [MINOR]; confirmed at REFINE): all three new providers are in scope. The owner's answers (D60-D62) make GPU.ai, Packet.ai and RunPod rentable in 0.4.0 with the stated risks; the architect's conditional "not built" path is closed.
- D59 (PM, 0.4.0 PLAN, [MINOR]): the GPU provider comparison (REQ-116) is a git-ignored file; its path is chosen by the architect and listed in .gitignore. Facts come from the providers' public documents with sources and dates; the PM has no web access and does not invent figures.
- D60 (owner Q1, 0.4.0 REFINE): GPU.ai rental uses one deadline per rental = run-time limit + waiting time (download window). An unfinished or failed job keeps billing until the end of the window, within the reserved amount (price per hour times (run-time limit + window)). The owner is warned on the rental screen. Changed REQ-111 (GPU.ai exception) and REQ-112 (warning text).
- D61 (owner Q2, 0.4.0 REFINE): Packet.ai is rented with the owner's risk confirmation (REQ-112) at each rental. No destroy timer and no cost reading are documented: if the laptop is off the machine bills until the owner destroys it, with no upper bound known. Owner accepts. REQ-112 names it.
- D62 (owner Q3, 0.4.0 REFINE): RunPod is offered in 0.4.0, flagged: the rental screen says that its exit termination and SSH path are unverified live; the owner confirms at each rental (REQ-112).
- D63 (owner Q4, 0.4.0 REFINE): launcher. Linux: the app writes a desktop entry (REQ-120). macOS and Windows: CI builds an application bundle and a Windows build with a shortcut, both unsigned and not tested by the owner (REQ-120). A per-user installer is a later version (roadmap). No launcher question is open.
- D64 (architect's obligations, 0.4.0 REFINE 2, aligned with ai-docs/architecture-providers.md § Obligations): REQ-010, 011, 013, 102, 104, 105, 106, 111, 112, 114 rewritten per provider and set to (planned) because their text changed (D41 precedent); the Vast.ai parts are as built in 0.3.0 and return to (implemented) at STATUS. Vast.ai keeps its behaviour with no extra confirmation (REQ-112). GPU.ai: one-off public key on the owner's account per rental, removed after destroy; RunPod: one-off public key in the pod environment; Packet.ai: the owner's standing account key registered once in its console, the app writes no key, so its access is not one-off (REQ-105, REQ-114). [MINOR] GPU.ai reservation uses the deadline rounded up to whole hours (REQ-011, REQ-111): the cap is then slightly above price x (run-time limit + window); the owner is warned.
- D65 (PM, 0.4.0 STATUS, from the PE report): 0.4.0 REQs implemented: REQ-001, 010, 011, 013, 040 (re-covered by a layout test), 102, 104..120; REQ-107..120 with fake-based tests only (fake servers per provider; the native window tested without a screen). Remaining owner acceptance: live steps (Future work). Accepted deviations (command, not product changes): hand-written markdown reader handles only `- ` list items; audio previews open in the system player; Linux launcher file is voice-podcast.desktop; Windows shortcut targets the exe file name only and may not resolve after unzipping; axum and tokio stay dev-dependencies (fake Vast.ai server). [MINOR]
- D66 (PM, 0.4.0 STATUS): 0.4.0 "(planned)" wording removed from docs/business*.md. No requirement of 0.4.0 remains planned.

## Rejected ideas
- XTTS-v2, Piper, Chatterbox in 0.1.0 (see D5).
- Stopping instead of destroying rented machines (still bills for disk).
- Automatic switch to cloud when local is slow (REQ-007).
- Multi-user; accounts; online publishing.
- Overlapping speech as out of scope: reversed by the owner's 0.3.0 request (REQ-096..098).
- Automatic destruction of an instance that holds unrecovered results (loses the model; D26, D36, D41).
- Questions only in chat (D19).
- Vast.ai volume and owner's bucket as long-living storage (D46 rejected; D47 owner: no storage at all).
- Storage left in a cloud account with a write-only key per job (D40, superseded by D47).
- Web page or browser UI in any form (D54).
- One separate file per emotional style for recording (D57: one markdown document is enough).
- Per-sentence tone marks in 0.4.0 (D57: later work).
- GPU.ai run-time limit only, without the window in the same deadline (rejected by owner's Q1 answer, D60).
- Packet.ai rental without the risk confirmation (D61: owner confirms each rental).

## Risks (product)
- R1 Voice quality not proven until listening (owner acceptance).
- R2 Laptop speed unproven.
- R3 Third-party C runtime licence and checkpoint loading [verify].
- R4 Vast.ai details unverified: instance timer, scoped keys, host name, prepaid rules, offer fields and cost API/CLI [verify]; 0.3.0 relies on a timer that destroys the machine at the end of the waiting time (D48, REQ-104) [verify, architect].
- R5 Commercial-use licences of shipped components.
- R6 Legal: consent, platform disclosure, EU AI Act: owner's responsibility.
- R7 Cost overrun from bugs: REQ-010..014, fake-server tests; 0.3.0 adds waiting-time cost (REQ-106, owner accepted). 0.4.0 adds three providers: same tests per provider (REQ-115).
- R8 Misuse: the model can imitate the owner; backups private (REQ-039).
- R9 Scope size: partial delivery must be reported. 0.4.0 is larger (R19).
- R10 (0.2.0) A finished training is lost if the app stays closed until the waiting time ends (REQ-104); the owner is warned.
- R11 (0.2.0) Longer recordings and detailed presets raise cost; the 6 USD default may block a job (D52).
- R12 Process: Rust and library updates before release may change behaviour; the full gate must pass after them.
- R13 (0.3.0) Three unmaintained libraries flagged by a dependency audit; principal-engineer / architect decide replacement. Not a product REQ.
- R14 (0.3.0) A machine waiting for download keeps billing (D47); results waiting at start-up are listed (REQ-104).
- R15 (0.3.0) Overlap and interruption rendering may sound unnatural; judged by listening only.
- R16 (0.3.0) Imported recordings of uneven quality or wrong transcripts; same checks apply (REQ-026, REQ-028).
- R17 (0.4.0) Native UI rewrite: every screen is rebuilt, so the regression risk is high; REQ-107 must be checked screen by screen.
- R18 (0.4.0) Provider APIs differ: destroy timer, cost reading, offer fields, billing model, SSH access are not verified for GPU.ai, Packet.ai and RunPod. REQ-112 is the safety net; the architect verifies against their documents.
- R19 (0.4.0) Scope size: native UI + three providers + markdown script + launcher in one version. Partial delivery is reported at STATUS (D58).
- R20 (0.4.0, owner accepted, D61) Packet.ai machine bills without upper bound if the laptop is off and the owner does not destroy it.
- R21 (0.4.0, owner accepted, D60, D64) GPU.ai unfinished or failed job bills to the end of its deadline (rounded to whole hours) if the laptop is off; the reservation caps it.
- R23 (0.4.0, D64) Packet.ai access is a standing account key, not one-off; its key stays in the owner's console (REQ-105, REQ-114).
- R22 (0.4.0, D62) RunPod exit termination and SSH path unverified live; a failed destroy keeps the pod on the start-up list.
- R24 (0.4.0 STATUS) Native window not run on a screen; REQ-107 and REQ-040 rest on fake/layout tests; owner checks screen by screen (Future work).

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- The owner will create accounts with GPU.ai, Packet.ai and RunPod when he wants to use them (0.4.0, assumption).
- Owner's recordings and scripts: owner's own sentences or public domain only. The emotional takes are acted by the owner himself.
- Speed and cost figures in the plan are estimates until measured.
- Vast.ai exposes offers and billed cost through its API or CLI (to verify live, owner acceptance).
- (0.3.0) The owner accepts that a machine waiting for download keeps billing (D47, D48).
- (0.4.0) The owner's markdown application can open a `.md` file from the app (assumption; the app uses the desktop's default application).
- (0.4.0) The owner accepts the three provider risks of D60-D62 for each rental he confirms.

## Open questions
- None. The architect's Q1..Q4 were answered at the 0.4.0 REFINE (D60-D63). Provider APIs are an architect check (R18), not an owner question.

## Future work (postponed or for owner acceptance)
- Chatterbox fallback (licence and Italian quality first).
- Per-line emotion tag in the editor (later version); per-sentence tone in the markdown script is part of the same later work (D57).
- Explicit cut-point mark for interruptions (D42).
- Other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use.
- Replace or accept the three unmaintained dependencies (R13): principal-engineer / architect.
- Owner acceptance after 0.3.0 (live steps): one real training downloaded and its machine destroyed at once, one waiting-time expiry, one cloud render downloaded, one import of external recordings, one overlap render listened to, a check that no instance is left.
- Owner acceptance after 0.4.0 (live steps, owner approval): one live rental and destruction on each of GPU.ai, Packet.ai and RunPod, a check that no instance is left (Packet.ai: also that nothing bills after a destroy), the native window checked screen by screen, the macOS bundle and Windows shortcut checked by the owner if he wants them.
- Per-user installer for Linux, macOS and Windows (later version, D63).

## Status
- 0.1.0 STATUS: 70 REQs implemented.
- 0.2.0 STATUS: implemented REQ-014, 023, 027, 084, 085..095 (fake-server tests only).
- 0.3.0 STATUS (fake server and fake storage tests only): implemented REQ-096..106, REQ-015, 039, 081, 090, 092, REQ-011, 012, 013 with the new wording; REQ-011 default 6 USD.
- 0.4.0 PLAN: REQ-001 changed to planned (native UI); REQ-107..119 added as planned.
- 0.4.0 REFINE (owner's answers Q1-Q4): REQ-111 GPU.ai exception, REQ-112 wording (each rental, Packet.ai and RunPod named), REQ-120 added (launcher). Next free ID: REQ-121. 0.4.0 STATUS (PE report): implemented as in D65; the rest of 0.4.0 is implemented too; no 0.4.0 REQ remains planned.
