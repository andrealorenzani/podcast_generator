# Episode generator (0.7.0)

The owner's tool for writing a first draft of an episode script before it is recorded and encoded. It is not part of the desktop program: it is a command of the development environment. It writes a script file in the format of [script-guide.md](script-guide.md), which the owner then opens in the app and encodes as usual.

## Purpose and users

- **User:** the owner only, on his laptop, with the private actor files in `podcast_secret_files/` (git-ignored).
- **Problem solved:** a discussion between several voices takes long to write by hand. The owner wants a complete draft on a chosen topic, where each participant speaks in its own personality and checks facts on the web.

## Inputs

- The episode length in whole minutes.
- Two or more actors, named as in their actor files (`*.actor.md`). The first named is the host.
- A detailed topic prompt. The language is Italian or English (REQ-008); by default it is the language of the prompt.

## How an episode runs

1. The host opens the episode, introduces the topic and asks another actor to speak. The host also moderates by interrupting.
2. Each actor searches the web on the topic, in the way its personality suggests (a technical, logical actor looks for figures from authoritative sources), before and during the discussion.
3. Actors speak as long or as briefly as they like. Before a turn is recorded, the others see it and may cut into it (interrupt or talk over it) or ask to add something; the speaker decides whether to give way or to talk on.
4. The documenter only carries words between the actors: it never tells them what to say or how long to speak. Every sentence goes through it.
5. When the length is reached, the host moderates the end: final questions, then the announcement of the end.
6. All actors stop. The documenter writes the episode in the script format and saves it in `podcast_secret_files/episodes/`, under a file name that summarises the topic.

No voice is rendered by the generator. Voices are chosen and rendered in the app.

## Requirements

- REQ-149 (implemented): The generator takes the episode length in whole minutes (1 to 180), two or more actors and a detailed topic prompt in Italian or English. It refuses to start when an input is missing or invalid and says which one.
- REQ-150 (implemented): The actors are read only from `*.actor.md` files in `podcast_secret_files/`. The first actor named is the host; the host opens the episode, introduces the topic, asks another actor to speak and may interrupt to moderate.
- REQ-151 (implemented): Each actor keeps its own separate context from the start to the end of the episode. No actor is stopped before the episode ends. Limit: checked only by assertions on the command and actor definition files (ADR-090); the live run (actors continued with SendMessage, context growth) is not verified and is the owner's acceptance.
- REQ-152 (implemented): Before and during the discussion each actor may run web searches on the topic, chosen by its personality; a technical, logical actor uses authoritative sources. Search queries contain topic terms only, never personal details from the actor files. Limit: checked only by assertions on the command and actor definition files (ADR-090); live searches are the owner's acceptance.
- REQ-153 (implemented): Turns have any length. The other actors see each turn before it is recorded and may cut into it (interrupt or overlap) or offer something to add; the speaker decides how to take it. The documenter records speaker, addressee and every cut-in with its place, and passes what was heard to all actors. Actors do not message each other directly. (Changed in 0.7.2, owner's request.)
- REQ-154 (implemented): The documenter ends the discussion when the length is reached (estimate: 130 words per minute, within 10%). Then the host moderates the closing: final questions, then the announcement of the end.
- REQ-155 (implemented): The episode is saved as a script in one of the formats of the script guide, in `podcast_secret_files/episodes/`, under a file name that summarises the topic. Actor names match the actor files, and overlap, interruption and emotion marks are the ones the script guide allows. Without a named format the script is plain text (D98).
- REQ-156 (implemented): Actor files, the discussion record and the episode stay in the git-ignored folder. They are sent only to the model calls and the web searches of the episode itself.

## Key decisions (0.7.0)

- D93 (PM, [MINOR]): the generator is an owner's tool, not a feature of the desktop program. The app is unchanged in 0.7.0. The output is a script file only.
- D94 (PM, [MINOR]): the host is the first actor named, as the request states.
- D95 (PM, [MINOR]): length is estimated at 130 words per minute of speech, the usual pace of a spoken discussion, with a tolerance of 10%. The owner may tune the rate later.
- D96 (PM, [MINOR]): the language is Italian or English (REQ-008); the prompt sets it, and a prompt in another language is refused.
- D97 (PM, [MINOR]): actors run on the cheapest model available to the command. Cost is not capped in 0.7.0; the owner watches it.
- D98 (PM, [MINOR]; extended at 0.7.0 STATUS): the script is written in plain text (`Name:` lines), the simplest format of the script guide, whatever format the prompt names; the owner converts it in the app.
- D99 (PM, [MINOR]): the discussion record is kept beside the episode file, as a tab-separated file, so the owner can read who said what. Resuming an unfinished episode after a crash is not in 0.7.0.
- Length (STATUS, engineer's sanity bound, [MINOR]): accepted from 1 to 180 minutes; the owner may change the bound.
- Script check (STATUS): the helper is stricter than the app: an unknown actor name is refused (the app only warns), and any square bracket in the text is refused. The helper also accepts an `overlap` kind so scripts can carry `[overlap]`.

## Out of scope (0.7.0)

- Rendering the episode into audio (done in the app).
- Resuming an unfinished episode after a crash or a closed session.
- Checking the facts said by the actors: the owner reviews the script.
- A cost cap, or a maximum episode length.
- Publishing the generator or its output outside the owner's folder.

## Risks and known limitations

- Length in words is an estimate; the real spoken length is known only after encoding.
- The app starts an interruption or overlap at the middle of the turn before, so the script splits a turn that was cut into; a cut very close to the start or the end of a split may land a word early.
- Every turn is shown to each listener before it is recorded, so an episode costs more messages than in 0.7.1.
- A long episode with several long-lived actors fills their context; the length of an episode may be limited by that.
- Cost per episode is not measured yet.
- Quality (natural discussion, correct facts) is judged by the owner reading the script.
- Web search results may be wrong or old; the actors cite their sources in the discussion record.
