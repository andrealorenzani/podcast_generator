# Editor, actors and episodes

The owner writes the episode in one main window, whose large text editor takes most of the space. Everything else opens as a popup over that window, so the text is never lost.

## Main window

```
+------------------------------------------------------------+------------------+
| Actors:  [Andrea]  [Beatrice]  [Carlo]                     | ACTORS (3 of 5)  |
+------------------------------------------------------------+  Andrea    model |
| Title: ______________   Language: [Italian v]              |  Beatrice  descr.|
|                                                            |  Carlo     descr.|
|  Andrea: Good morning, Beatrice, how are you?              |  [+ Add actor]   |
|  Beatrice: All good, and you?                              |                  |
|                    MAIN TEXT EDITOR                        | [Settings]       |
|                                                            | [Train a voice   |
|                                                            |  model]          |
+------------------------------------------------------------+                  |
| Format: plain text (detected)   2 turns   about 4 s audio  | [Encode episode] |
+------------------------------------------------------------+------------------+
```

- The editor takes the space not used by the actor bar, the status line and the sidebar (about 80% of the width). It has a large readable font, line numbers, one colour per actor, undo, find and replace, and saves automatically.
- The actor bar shows the configured actors in their colours. Clicking a name starts a new turn for that actor, written in the current format.
- The status line shows the format, the number of turns and the estimated audio length.
- The sidebar, from top to bottom: **Actors** (add, rename, remove, preview, export a model), **Settings** popup, **Train a voice model** (training popup, see [business-voices.md](business-voices.md)), **Encode episode** at the bottom (encoding popup).

## Text formats

The three formats are read into the same list of turns (actor, text).

- **Plain text:** the actor's name at the start of a line, followed by `:`. Example: `Andrea: Good morning, Beatrice, how are you?`
- **YAML:** a `discussion` list, the actor as a list item with the text indented below. The app reads this layout with its own parser; the standard form `- Andrea: Good morning` is accepted too.
- **XML:** a `<discussion>` root, the actor's name as the tag, for example `<Andrea>Good morning, Beatrice, how are you?</Andrea>`.

Rules:

- Actor names start with a letter and contain only letters, digits, `-` and `_`, so that they work in all three formats. Names are matched ignoring case. `discussion` and names starting with `xml` are reserved.
- In plain text only a configured actor's name starts a turn; other lines continue the previous turn. A line that looks like an unknown name is underlined. Text before any name is read by the default actor.
- In YAML and XML an unknown name is an error and encoding waits until it is fixed.
- The editor detects the format and shows it; the owner can override it.
- Problems (unknown actor, unclosed tag, empty turn) are underlined while typing, with a message that says how to fix them.
- Broken input never crashes the app.

## Overlaps and interruptions (0.3.0)

Real conversations overlap. The owner can mark a turn that starts while the previous turn is still speaking:

- **Overlap:** the marked turn starts at the middle of the previous turn's audio. Both voices play together; the previous voice is lowered by 6 dB while they overlap.
- **Interruption:** the marked turn starts at the same point, and the previous voice stops abruptly there (a fade of about 20 ms avoids a click). The interrupting turn then plays to its end.
- **Marks:** in plain text and YAML, `[overlap]` or `[interrupt]` at the start of the turn's text, for example `Beatrice: [interrupt] Wait, that is not right.`. In XML, an attribute on the actor's tag, for example `<Beatrice interrupt="yes">Wait, that is not right.</Beatrice>`. The same dialogue gives the same turns in every format.
- A mark on the first turn of an episode is an error. The point of the cut is fixed at the middle of the previous turn; choosing another point is future work.

## Emotion tags (0.6.1)

- The emotions are the emotional styles of the recording script (neutral, cheerful, serious, sad, angry, surprised, tender, questioning, excited, whispered, laughing).
- Example, plain text: `Beatrice: [cheerful] Good morning.`; combined with a mark: `Beatrice: [interrupt] [angry] That is not right.`; XML: `<Beatrice emotion="angry">That is not right.</Beatrice>`.
- The tag is part of the turn, so the same dialogue gives the same turns in the three formats (REQ-143, REQ-134). Its audible effect is judged by listening (REQ-144).

## Actors

- Up to **5 actors**, saved in the configuration and reused between episodes. A sixth is refused.
- Each actor has a name and **either** a voice model **or** a voice description; never both, never neither.
- A voice description uses the Qwen3-TTS VoiceDesign model (1.7B only) and one fixed reference sample kept for consistency. No real person is involved.
- Renaming an actor offers to update the text.
- A preview button plays a short sample of the actor's voice.

## Rendering an episode on the laptop

1. The text is normalised (numbers, dates, acronyms) and the pronunciation list of the language is applied.
2. It is split into sentences; paragraph breaks become longer pauses.
3. Each sentence is generated and saved on its own, so a crash or reboot resumes where it stopped.
4. Suspicious clips (wrong length, long silence) are flagged and generated again with another seed.
5. Generation runs one actor at a time, so only one model is in memory; the clips are assembled in script order with matching loudness and pauses between turns. From 0.3.0, marked overlaps and interruptions are mixed at their points (see above).
6. The result is joined, normalised to about -16 LUFS and exported as MP3 or WAV.
7. Automatic sleep is blocked while the job runs, and the owner is notified when it is done.

The **encoding popup** offers **Encode on this laptop** (default) or **Send to Vast.ai** (see [business-cloud.md](business-cloud.md)), each with estimated time and cost. It shows the progress and queue, a preview, and lets the owner redo one line. It can be closed while the job runs.

Italian and English only.

## Disclosure

Each export includes a note stating that the voices are synthetic (computer-generated), for the owner to publish with the episode. The owner is responsible for the platform rules.

## Requirements

- REQ-040 (implemented): One main window: a large editor (about 80% of the width), the actor bar on top, the status line at the bottom and a narrow sidebar on the right.
- REQ-041 (implemented): The editor has a large readable font, line numbers, one colour per actor, undo, find and replace, and saves automatically.
- REQ-042 (implemented): The editor detects the text format (plain, YAML or XML), shows it, and lets the owner override it.
- REQ-043 (implemented): Problems (unknown actor, unclosed tag, empty turn) are underlined while typing, each with a message that says how to fix it.
- REQ-044 (implemented): The actor bar shows the configured actors in their colours; clicking a name starts a new turn for that actor in the current format.
- REQ-045 (implemented): The status line shows the format, the number of turns and the estimated audio length.
- REQ-046 (implemented): The three formats are read into the same list of turns (actor, text); the same dialogue gives the same turns in each format.
- REQ-047 (implemented): Plain text: only a configured actor's name starts a turn; other lines continue the previous turn; text before any name is read by the default actor; a name-like line of an unknown actor is underlined.
- REQ-048 (implemented): YAML: the `discussion` list with the text indented under each actor is read; the standard form `- Name: text` is accepted too.
- REQ-049 (implemented): XML: the actor's name is the tag inside `<discussion>`.
- REQ-050 (implemented): In YAML and XML an unknown actor name is an error and encoding waits until it is fixed; broken input never crashes the app.
- REQ-051 (implemented): Actor names start with a letter and contain only letters, digits, `-` and `_`; names are matched ignoring case and are unique ignoring case; `discussion` and names starting with `xml` are reserved.
- REQ-052 (implemented): Settings, training and encoding open as popups over the main window; closing a popup does not stop a running job, and the sidebar shows its progress.
- REQ-053 (implemented): Each episode has a title and a language (Italian or English), chosen in the main window; the language selects the scripts, normalisation and pronunciation list used.
- REQ-060 (implemented): Up to 5 actors, saved in the configuration and reused between episodes; a sixth actor is refused.
- REQ-061 (implemented): Each actor has a name and either a voice model or a voice description, never both and never neither.
- REQ-062 (implemented): Actors can be added, renamed and removed, and each has a preview button that plays a short sample.
- REQ-063 (implemented): Renaming an actor offers to update the text of the episode.
- REQ-064 (implemented): Each trained actor has its own model, because a fine-tuned model holds one speaker.
- REQ-065 (implemented): A voice description uses the Qwen3-TTS VoiceDesign model (1.7B) with one fixed reference sample; no real person is involved.
- REQ-070 (implemented): The encoding popup offers Encode on this laptop (default) or Send to Vast.ai, each with estimated time and cost, and it can be closed while the job runs.
- REQ-071 (implemented): Text is normalised (numbers, dates, acronyms) and the pronunciation list of the language is applied; the owner maintains the list in Settings.
- REQ-072 (implemented): Text is split into sentences; paragraph breaks become longer pauses.
- REQ-073 (implemented): Each sentence is generated and saved on its own; an episode survives a crash or reboot and resumes where it stopped.
- REQ-074 (implemented): Suspicious clips (wrong length, long silence) are flagged and generated again with another seed.
- REQ-075 (implemented): Generation runs one actor at a time; clips are assembled in script order with matching loudness and pauses between turns.
- REQ-076 (implemented): The result is joined, normalised to about -16 LUFS, and exported as MP3 or WAV.
- REQ-077 (implemented): Automatic sleep is blocked while a job runs, and the owner is notified when it is done.
- REQ-078 (implemented): Jobs are queued; the owner sees progress, previews a line and can redo one line.
- REQ-079 (implemented): Each export carries a note that the voices are synthetic (computer-generated).
- REQ-133 (implemented): The main area has a Save text button that writes the episode text to a file chosen by the owner, in the current format; saving does not change the text in the editor.
- REQ-134 (implemented): Changing the text format rewrites the text automatically into the new format, with the same turns and the same overlap, interruption and emotion marks (REQ-046, REQ-096, REQ-143). If the text cannot be read in the current format, nothing is changed and the problem is shown (REQ-043).
- REQ-132 (implemented): Encode episode, when sent to a GPU provider, shows the rental options of REQ-130 (provider, GPU model, memory, disk, maximum price per hour, maximum run time, waiting time), each as a dropdown with its default, and the Check costs button (REQ-131). The training options (REQ-128, REQ-129) do not apply: the cloud render uses the voice's own model size and cannot change it (REQ-095).
- REQ-096 (implemented): A turn can be marked as an overlap or an interruption of the previous turn, in all three formats: `[overlap]` or `[interrupt]` at the start of the text in plain text and YAML, an `overlap="yes"` or `interrupt="yes"` attribute on the actor's tag in XML; the same dialogue gives the same turns (REQ-046).
- REQ-097 (implemented): A marked turn starts at the middle of the audio of the previous turn. An overlap plays both voices together, the previous one lowered by 6 dB while they overlap; an interruption stops the previous voice abruptly at that point with a fade of about 20 ms.
- REQ-098 (implemented): A mark on the first turn is an error shown as in REQ-043; the status line shows the number of overlaps and interruptions.
- REQ-143 (implemented): A turn may start with an emotion tag: one of the emotional style names of REQ-086 in square brackets, for example `Beatrice: [cheerful] Good morning.`. Tags are matched ignoring case. The tag may follow an overlap or interruption mark (`[interrupt] [cheerful] ...`). In XML it is an `emotion="cheerful"` attribute on the actor's tag. A turn without a tag is rendered as before this version. An unknown emotion tag is an error shown as in REQ-043, and encoding waits until it is fixed.
- REQ-144 (implemented): A tagged turn is rendered in the emotional style of its tag for an actor with a trained voice model. Limit (0.6.1): for an actor with a voice described by text (no trained model) the tag does not yet change the audio, because the app renders that voice as a clone of its preview clip. How clearly the voice shows the emotion is judged by listening (R30).
- REQ-145 (implemented): The script guide has a section on generating a script with a text-generation tool: a prompt the owner can copy, which gives the actors' names, the three formats, the marks and emotion tags allowed, and the rule to use only them; and an example output that the app reads without errors.
- REQ-157 (implemented): The episode text editor accepts the common actions on text: cut, copy, paste, select all, delete, undo and redo, with the usual keyboard shortcuts (Ctrl or Cmd, plus Shift+Insert and Ctrl+Insert for paste and copy) and a right-click menu with the same actions. Pasted text is plain text; it is read, underlined and saved like typed text (REQ-041, REQ-042, REQ-043).

## Known limits

- Overlap lowers the earlier voice only while both voices are heard (accepted deviation, 0.3.0).
- The wording of the disclosure note and the platform rules are the owner's responsibility.
- Emotion tags (0.6.1): for an actor with a voice described by text (no trained model) the tag does not yet change the audio (REQ-144); the effect for trained voices is judged by listening (R30).
