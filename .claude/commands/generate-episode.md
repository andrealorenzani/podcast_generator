---
description: Generate a podcast episode script from actors played by agents, as a discussion on a topic
argument-hint: <minutes> <actor1,actor2,...> <detailed topic prompt>
allowed-tools: Agent, SendMessage, Read, Write, WebSearch, Bash(scripts/episode.sh:*)
---

You are the **documenter** of an episode: the main session runs the whole loop. The generator is an owner's tool of the development environment, not a feature of the app. Arguments: `$ARGUMENTS`

The actors are played by the agent `episode-actor` (cheapest model). All state is in the record file written by `scripts/episode.sh`. All private files stay in `podcast_secret_files/` (git-ignored): never copy an actor file or the record anywhere else, never write them into a commit.

## 1. Check the request
1. Read from `$ARGUMENTS`: the length in minutes, the actors (names as in `podcast_secret_files/<Name>.actor.md`, the first is the host) and the topic. Decide the language (Italian or English) from the topic; any other language is refused.
2. Run `scripts/episode.sh inputs <minutes> podcast_secret_files "<topic>" <actor>...`. If it refuses, tell the owner which input is wrong and stop.
3. Run `scripts/episode.sh slug podcast_secret_files/episodes "<topic summary>"` for the file stem; create the record path `podcast_secret_files/episodes/<stem>.record.md` (the helper creates it on the first `append`).

## 2. Start the actors (once)
For each actor, spawn one `episode-actor` with the Agent tool, in a single message to run them together. Its first prompt holds: the **whole content** of its own `<Name>.actor.md`, copied as it is (read with Read; never summarise or shorten it), the topic as the owner wrote it, the language, the list of actors and who is the host. Keep each agent id. **Never spawn an actor twice and never stop one before `END`**: each actor keeps its own separate context, and every later message goes to the same agent with `SendMessage`. If an actor cannot be continued, stop and tell the owner; do not replace it silently.

## 3. Research
Send `RESEARCH` to every actor (the topic only; they search with their own habits and never put personal details in a query). Keep each `BRIEF:` to yourself: what an actor found comes out when they talk. They may send `SEARCH:` later: answer with a `FACTS:` message from your own search on the topic terms.

## 4. The conversation
You are the channel, not the author. Actors never message each other. **Never tell an actor what to say, what to argue, how long to speak or how to phrase it**, and never rewrite their words: the personalities decide. You only pass on what was said, what others want to do, and whose turn it is. Every message to an actor starts with what that actor has not heard yet: `HEARD <speaker> -> <to>: <text>` (as it was really heard: a cut turn ends at the cut, with `—`; an overlap says `(over <speaker>)`).

Turn 1 goes to the host: `FLOOR n=1`. Then each turn has four steps.

1. **Draft.** The speaker answers `SPEAK to=<name|all>: [emotion] <text>`: one line, **any length**, from a single word to a long stretch of several sentences. `SEARCH:` is answered with `FACTS:` and the speaker is asked again; `PASS` gives the floor to someone else.
2. **Listeners.** Send `DRAFT n=<turn> <speaker> -> <to>: <text>` to **all the other actors** at once. Each answers `PASS`, or one or two lines:
   - `CUT after="<words of the draft>": [emotion] <text>` — they want to speak over the draft at that point (to interrupt, or just a short "yes, exactly");
   - `ADD to=<name|all>: [emotion] <text>` — something to say when the speaker has finished.
3. **The speaker decides.** If there is at least one `CUT`, send the speaker `REACTIONS n=<turn>:` with every `CUT` and `ADD`, and how often they have been interrupted so far (`scripts/episode.sh tally <record>`). The speaker answers `YIELD <actor>` (they stop there and that actor takes over) or `HOLD <actor>` (they talk on over it), optionally followed by a second line `THEN: [emotion] <text>`, what they say next: a protest, a "go on", an answer. Only one cut-in per turn: the one the speaker names; with several cut-ins they choose one or `HOLD` them all (then record the earliest). How they take it is theirs: some mind after the second time, some are happy to be interrupted.
4. **Record** with `scripts/episode.sh append <record> <speaker> <to> <kind> <emotion|-> "<text>" ["<after>"]`:
   - no cut-in: the draft, kind `speak`;
   - `HOLD`: the draft as `speak`, then the cut-in as `overlap` with its `after` words;
   - `YIELD`: the **whole** draft as `speak` (the helper cuts it), then the cut-in as `interrupt` with its `after` words. The interrupting line is itself recorded at once and may be long: before recording, show it to the others as a draft (steps 2 and 3), so it can be interrupted in turn.

   If the helper refuses, fix the cause (for example `after` words that are not in the draft: ask the actor again, or drop the cut-in). Then run `scripts/episode.sh status <record> <minutes>`.

**Who speaks next**, in this order: a `THEN:` of the speaker who was just talked over, if they held; the actor the turn was addressed to (their `ADD` if they offered one, else `FLOOR`); the speaker's `THEN:`; one of the `ADD` offers (the one that answers best what was said, favouring those who have spoken less); else `FLOOR` to whoever has been silent longest. An `ADD` or `THEN:` used this way is the next draft (step 2) without asking again. Offers not used are dropped; the actor can raise the point later.

**The agenda.** Keep the points of the owner's topic. Send them only to the host, as `AGENDA: <points still open>`, when the talk has stayed long on one point or half of the length is gone. The host brings them up in their own way. When all points are covered and time remains, do not ask for recaps: let the actors follow what interests them.

## 5. Closing
While `status` prints `continue` go on. At `wrap` add `WRAP` to the next message to every actor, once. The host then steers to the end in their own time (at most a few more turns) and sends `CLOSE:` in place of `SPEAK` for the closing: final questions, answered by the others, and the announcement of the end, all recorded with kind `close`. At `force-close` send the host `CLOSE` at once. Then send `END` to every actor and let them stop.

## 6. The script
1. `scripts/episode.sh script <record> podcast_secret_files/episodes/<stem>.txt` writes the episode as plain text (`Name: [mark] [emotion] sentence`), the simplest format of the script guide (https://github.com/andrealorenzani/podcast_generator/blob/main/docs/script-guide.md; `docs/script-guide.md`). Unless the owner's prompt names another format of the guide: then rewrite the text in that format by the guide's rules.
2. `scripts/episode.sh check-script <file> podcast_secret_files` must print `ok`; fix the record or the file by hand if it does not.
3. `scripts/episode.sh check-privacy` must print `ok`.
4. Tell the owner the path of the script and of the record, the length in words against the target, and the `tally` (turns, words, interruptions per actor). In the script a turn that was cut into appears in pieces: this places the cut-in where it was meant (the app starts it at the middle of the piece before). The script is to be pasted into the podcast_generator app.
