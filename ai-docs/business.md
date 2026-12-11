# Business notes (AI-only, owner: product-manager)

## Index of human docs
- docs/business.md § Business — L1-4 (4 lines)
- docs/business.md § Purpose — L5-10 (6 lines)
- docs/business.md § Users — L11-15 (5 lines)
- docs/business.md § Problems solved — L16-22 (7 lines)
- docs/business.md § Features — L23-33 (11 lines)
- docs/business.md § Requirements — L34-44 (11 lines; REQ-001..008)
- docs/business.md § Key decisions — L45-57 (13 lines)
- docs/business.md § Out of scope for 0.1.0 — L58-66 (9 lines)
- docs/business.md § Delivery phases (from the plan) — L67-79 (13 lines)
- docs/business.md § Known limitations (expected for 0.1.0) — L80-86 (7 lines)
- docs/business.md § Sub-documents — L87-91 (5 lines)
- docs/business-cloud.md § Cloud use and cost safety — L1-4 (4 lines)
- docs/business-cloud.md § Rules — L5-13 (9 lines)
- docs/business-cloud.md § Requirements — L14-28 (15 lines; REQ-010..016, REQ-080..084)
- docs/business-cloud.md § Known limits — L29-32 (4 lines)
- docs/business-voices.md § Voices: recording, training and saved voices — L1-4 (4 lines)
- docs/business-voices.md § Recording — L5-16 (12 lines)
- docs/business-voices.md § Training — L17-33 (17 lines)
- docs/business-voices.md § Saved voices — L34-41 (8 lines)
- docs/business-voices.md § Consent and privacy — L42-47 (6 lines)
- docs/business-voices.md § Requirements — L48-69 (22 lines; REQ-020..039)
- docs/business-editor.md § Editor, actors and episodes — L1-4 (4 lines)
- docs/business-editor.md § Main window — L5-27 (23 lines)
- docs/business-editor.md § Text formats — L28-44 (17 lines)
- docs/business-editor.md § Actors — L45-52 (8 lines)
- docs/business-editor.md § Rendering an episode on the laptop — L53-66 (14 lines)
- docs/business-editor.md § Disclosure — L67-70 (4 lines)
- docs/business-editor.md § Requirements — L71-103 (33 lines; REQ-040..053, REQ-060..065, REQ-070..079)
- docs/business-editor.md § Known limits — L104-107 (4 lines)

Sub-documents of this file: `ai-docs/business-spec.md` (full detail of the 0.1.0 plan: models, Vast.ai API, formats, pipeline, verify list). Read by path when a task needs it.

## Requirements (version 0.1.0; implemented per STATUS, see Status)
- REQ-001..008: local app, key storage, settings, dependencies, speed check, model size, speed target, languages (docs/business.md).
- REQ-010..016: cost safety and Vast.ai credit (docs/business-cloud.md).
- REQ-020..039: recording, training, saved voices, consent, privacy (docs/business-voices.md).
- REQ-040..053: main window, formats, popups, episode language (docs/business-editor.md).
- REQ-060..065: actors (docs/business-editor.md).
- REQ-070..079: encoding and disclosure (docs/business-editor.md).
- REQ-080..084: cloud rendering (docs/business-cloud.md).
- Numbering gaps (REQ-009, 017-019, 054-059, 066-069) are unused; never reuse an ID. Ranges above are by area, not contiguous.

## Decisions (with reasons)
- D1 Scope 0.1.0 = full plan (phases 0-5), one version. Reason: owner's explicit request. The plan's stop points ("decide after phase 0 and phase 2") become owner acceptance after release, not code gates. Reason: the request overrides them.
- D2 Live paid steps (one real Vast.ai rental, one cloud render, listening test) are not run by agents. Reason: costs money and needs the owner's key and approval (plan says so). Automated tests use a fake Vast.ai server only; no real rental in the gate or CI.
- D3 Local rendering is the default; cloud per episode only, never automatic (plan).
- D4 Qwen3-TTS 1.7B Base default, 0.6B selectable (REQ-006). Reason: plan's first choice; Apache-2.0.
- D5 Chatterbox fallback not built in 0.1.0. Reason: plan lists it as fallback only; licence and Italian quality unverified.
- D6 Speed target: at most 5 h processing per audio hour (REQ-007). Reason: plan goal line ("4-5 hours per hour of audio is acceptable"); section 2 "5x real time or better" read as the same bound [MINOR].
- D7 Cost defaults 0.60 USD/h, 6 h, 5 USD per job [MINOR, assumption, editable].
- D8 API key: keyring when available, else 0600 file [MINOR; plan allows either; architect decides mechanism].
- D9 Consent: recorded confirmation in the app, not verified [MINOR; plan says "written consent" without a mechanism].
- D10 Disclosure: note in every export that voices are synthetic (REQ-079) [MINOR; plan says "say in each episode"; wording avoids the forbidden term in docs].
- D11 Platform: Ubuntu 24.04 laptop is the tested target; other OS may build but are not tested [MINOR].
- D12 Single user, one laptop; no accounts [MINOR; plan is for the owner only].
- D13 Actor names unique ignoring case (REQ-051) [MINOR; plan silent].
- D14 Minimum free disk 35 GB before install (REQ-004) [MINOR; plan says 20-35 GB].
- D15 Cloud rendering uses the cheapest offer that fits (REQ-084) [MINOR].
- D16 Acceptance that tests cannot check (naturalness, correct reading, real-laptop speed) is owner acceptance, not a REQ test. A REQ is marked implemented only when its automatable part has a test (e.g. speed ratio and threshold logic for REQ-005/007).

## Rejected ideas
- XTTS-v2 (non-commercial licence). Piper (not natural enough). Chatterbox in 0.1.0 (see D5).
- Stopping instead of destroying rented machines (stopped instance still bills for disk).
- Automatic switch to cloud when local is slow (REQ-007 says offer only).
- Overlapping speech and interruptions (out of scope).
- Multi-user, accounts, online publishing.

## Risks (product)
- R1 Voice quality not proven until listening (phase 0/2). Plan's central unknown.
- R2 Laptop speed unproven (3-10x expected with light runtime [estimate]).
- R3 Third-party C runtime: licence not stated; loading of fine-tuned checkpoints unknown [verify]. A non-commercial licence would block shipping it: architect must check before using it.
- R4 Vast.ai details unverified: instance timer, scoped keys, host name, prepaid rules [verify]. If the timer is unavailable, REQ-013 is reduced to the start-up check (REQ-014).
- R5 Commercial-use licences of every shipped component must be checked (CodeMirror MIT [verify], Python libraries, Whisper).
- R6 Legal: consent validity, platform disclosure rules and EU AI Act are the owner's responsibility (not checked by the app).
- R7 Cost overrun from bugs: mitigated by REQ-010..014, to be proved by fake-server tests.
- R8 Misuse: the model can imitate the owner; backups kept private (REQ-039).
- R9 Scope size: 0.1.0 is large (all six phases); partial delivery must be reported, not hidden.

## Assumptions
- The owner's laptop is the only machine; the owner has a Vast.ai account and a small prepaid credit.
- Owner's recordings and scripts: owner's own sentences or public domain only.
- Speed and cost figures in the plan are estimates until measured.

## Open questions
- None [SEVERE]. Minor defaults are in Decisions D6-D16.

## Future work (postponed)
- Chatterbox fallback (licence and Italian quality first).
- Overlapping speech; other operating systems; multi-user; more languages.
- C runtime for local rendering, only if its licence allows commercial use and it loads fine-tuned checkpoints.
- Owner acceptance after release: phase 0 listening and speed on the laptop; phase 2 one real rental with approval; phase 4 one cloud render with approval.

## Status
- 0.1.0 STATUS (first build): 70 REQs marked implemented in docs/business*.md, exactly the list reported by the Principal Engineer: REQ-001..008, 010..016, 020..039, 040..053, 060..065, 070..079, 080..084. Human docs changed: docs/business.md, docs/business-cloud.md, docs/business-voices.md, docs/business-editor.md (planned to implemented only, no text change).
- Decision D17: a REQ is implemented when its automatable part has a fake-based test (D16). Not yet proven for real, to be reported to the owner as acceptance: speech model output and naturalness (REQ-020..039 voice parts, REQ-074, REQ-076 loudness), live Vast.ai behaviour (REQ-013 timer, REQ-010..014, REQ-027, REQ-081), real sound card (REQ-021/022), laptop speed (REQ-005, REQ-007), listening test (REQ-032). Reason: owner's rule that live paid steps and listening are not run by agents (D2).
- Unused IDs: REQ-009, 017-019, 054-059, 066-069.
- Not implemented in this development: none of the 70 planned REQs.
