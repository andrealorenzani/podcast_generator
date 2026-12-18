# Episode generator: design (0.7.0, planned)

The generator is a command of the development environment, not part of the desktop program. The app gets no new code and no new crate. The generator is made of three files and one helper script:

| Part | File | Role |
|---|---|---|
| Command | `generate-episode` command file in the development folder | Runs the discussion: it is the documenter. It starts the actors, passes the floor, writes the record, decides the length and saves the script. |
| Actor | `episode-actor` definition file in the development folder | One generic definition for every actor. It has the web tools only: no file, no shell. The persona comes in the start prompt. |
| Helper | `scripts/episode.sh` | Deterministic steps: check the inputs, slug the file name, append a turn, count words, decide the length stage, write the script, check the script. Bash, awk and coreutils only. |

Business rules: [business-episodes.md](business-episodes.md). The technical plan and the decisions are kept in the project private notes.

## Run

1. The command reads its inputs (length in minutes, two or more actors, topic prompt) and checks them with `episode.sh inputs`. The actors are the `*.actor.md` files in `podcast_secret_files/`.
2. The documenter starts one actor per name, in the order named. Each start prompt holds the actor's persona and the topic, and asks for a web search brief (`BRIEF`, at most 150 words, with sources). The briefs go into the record.
3. The host (first actor) gets the first floor: the opening, and the question to another actor.
4. Each turn, the floor goes to one actor. The actor answers with one sentence (`SPEAK to=<name|all>: [emotion] sentence`), or with `SEARCH` to run one more web search first, or `PASS` when it has no floor.
5. The documenter appends the sentence to the record and sends it to every other actor as `HEARD`. Each listener answers `PASS`, or `INTERRUPT: sentence`.
6. At most one interrupt is granted per turn, by priority: the host, then the addressee, then the others in list order. The granted sentence becomes the next turn, marked `[interrupt]`. An actor interrupts at most once in four turns.
7. `episode.sh status` gives the stage from the word count (130 words per minute of target): `continue`, `wrap` (at 90% of the target, the host is asked to moderate the close) or `force-close` (at 110%, the close starts at once).
8. The host closes: final questions to named actors, then the announcement of the end (`CLOSE`). The documenter sends `END` to all actors and stops using them.
9. The documenter writes the script with `episode.sh script` (mechanical, no rewriting by a model) and checks it with `episode.sh check-script`. The files are saved in `podcast_secret_files/episodes/`:
   - `<slug>.txt`: the script, plain text (the format of the script guide, `Name:` lines);
   - `<slug>.record.md`: the discussion record (every turn with speaker, addressee and kind, the interrupts, the briefs with sources, the number of messages sent).

## Record line format

`T<n> | <speaker> | to=<addressee or all> | <speak|interrupt|close> | <sentence>`

The word count uses only the sentence field of `speak`, `interrupt` and `close` lines, without the square-bracket marks. The record is the only state: the documenter writes each line at once and reads the record again only through the helper.

## Consequences

- An episode with three actors and about 350 sentences sends about 1,000 resumed messages (each sentence to each other actor, plus the replies). The cost is not measured yet; the record counts the messages so the owner sees them (R33).
- The script is plain text in 0.7.0, even if the prompt names YAML or XML. The owner converts it in the app, which rewrites the text into the chosen format.
- A crash or a closed session ends the episode. The record stays on disk; resuming is future work (D99).
- The helper runs without a build, so the build memory limit does not apply to it.

## Tests

The rules are checked by `tests/episodes.rs` (Unix only): the helper on fixtures in `tests/fixtures/episodes/`, the length stages, the one-sentence rule, the slug, the git ignore of the private folder, and the rule phrases of the command and the actor definition. The app's own parser (`text::parse`) reads the valid fixture script and the invalid ones, so the helper's checks agree with the app. A live run with the owner's actor files is the acceptance (R35); it is not part of the tests.

## Security and privacy

- Actor files are read by the documenter only. The persona goes into the start prompt, which is sent to the model. The actor definition has no `Read`, `Write`, `Edit` or `Bash` tool, so it cannot open the private folder.
- Web search queries carry topic terms only (rule in the command and the actor definition); the owner checks the queries in the record's brief lines.
- The record, the actor files and the episode stay in `podcast_secret_files/`, which is git-ignored (`.gitignore`).
- The project's tool deny rules are unchanged.
