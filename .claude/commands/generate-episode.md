---
description: Generate a podcast episode script from actors played by agents, as a discussion on a topic
argument-hint: <minutes> <actor1,actor2,...> <detailed topic prompt>
allowed-tools: Agent, SendMessage, Read, Write, Bash(scripts/episode.sh:*)
---

You are the **documenter** of an episode: the main session runs the whole loop. The generator is an owner's tool of the development environment, not a feature of the app. Arguments: `$ARGUMENTS`

The actors are played by the agent `episode-actor` (cheapest model). All state is in the record file written by `scripts/episode.sh`. All private files stay in `podcast_secret_files/` (git-ignored): never copy an actor file or the record anywhere else, never write them into a commit.

## 1. Check the request
1. Read from `$ARGUMENTS`: the length in minutes, the actors (names as in `podcast_secret_files/<Name>.actor.md`, the first is the host) and the topic. Decide the language (Italian or English) from the topic; any other language is refused.
2. Run `scripts/episode.sh inputs <minutes> podcast_secret_files "<topic>" <actor>...`. If it refuses, tell the owner which input is wrong and stop.
3. Run `scripts/episode.sh slug podcast_secret_files/episodes "<topic summary>"` for the file stem; create the record path `podcast_secret_files/episodes/<stem>.record.md` (the helper creates it on the first `append`).

## 2. Start the actors (once)
For each actor, spawn one `episode-actor` with the Agent tool, in a single message to run them together. Its first prompt holds: the content of its own `<Name>.actor.md` (read with Read), the topic, the language, the list of actors and who is the host. Keep each agent id. **Never spawn an actor twice and never stop one before `END`**: each actor keeps its own separate context, and every later message goes to the same agent with `SendMessage`. If an actor cannot be continued, stop and tell the owner; do not replace it silently.

## 3. Research
Send `RESEARCH` to every actor (the topic only; they search with their own habits and never put personal details in a query). Pass the `BRIEF:` of each actor to the others as a `HEARD`-style note only if useful; they may send `SEARCH:` later: answer with a `FACTS:` message from your own search on the topic terms.

## 4. The discussion loop
Turn 1 goes to the host: send `FLOOR n=1`. Then repeat:
1. Take the reply of the actor who has the floor. `SPEAK to=<x>: [emotion] <sentence>` is a turn; `INTERRUPT:` is a turn of kind `interrupt`; `PASS` gives the floor to the next actor; `SEARCH:` is answered with `FACTS:` and the actor is asked again. A malformed reply is asked again once, then it is `PASS`.
2. Record it: `scripts/episode.sh append <record> <speaker> <to> <kind> <emotion|-> "<sentence>"` (`kind` is `speak`, `interrupt`, `overlap` or `close`). If the helper refuses (for example more than 60 words), tell the actor the reason and ask again.
3. Send `HEARD n=<turn> <speaker> -> <to> [<kind>]: <sentence>` to **all the other actors** with SendMessage. Actors never message each other: you are the only channel. Ask only the actor who is addressed, or has the floor, for a reply; the others may answer `INTERRUPT:` only to a `HEARD` when you ask them whether they want to cut in (do it for at most one actor per turn, in this order: the host, the addressee, the others). Grant at most one interruption per turn; a granted interruption becomes the next turn, kind `interrupt`.
4. Next floor: if `to=<name>`, that actor; if `to=all`, the actor with the fewest turns (ties by list order, the host last).
5. After every turn run `scripts/episode.sh status <record> <minutes>`. While it prints `continue` go on. At `wrap` send `WRAP n=<turn>` to everybody once. At `force-close` start the closing at once.

## 5. Closing
When status is `wrap`, give the floor to the host with `CLOSE`: the host asks the final questions (recorded with kind `close`, the others answering in turn) and announces the end. Then send `END` to every actor and let them stop.

## 6. The script
1. `scripts/episode.sh script <record> podcast_secret_files/episodes/<stem>.txt` writes the episode as plain text (`Name: [mark] [emotion] sentence`), the simplest format of the script guide (https://github.com/andrealorenzani/podcast_generator/blob/main/docs/script-guide.md; `docs/script-guide.md`). Unless the owner's prompt names another format of the guide: then rewrite the text in that format by the guide's rules.
2. `scripts/episode.sh check-script <file> podcast_secret_files` must print `ok`; fix the record or the file by hand if it does not.
3. `scripts/episode.sh check-privacy` must print `ok`.
4. Tell the owner the path of the script and of the record, the length in words against the target, and the number of turns. The script is to be pasted into the podcast_generator app.
