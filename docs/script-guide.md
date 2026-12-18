# Script guide

This guide explains how to write the script of an episode in the editor: the three text formats, the actor names, the overlap and interruption marks, the emotion tags, the errors the app reports and how to fix them. The section [Generating a script with a text tool](#generating-a-script-with-a-text-tool) gives a prompt for writing a script with a text-generation tool.

Business rules: [business-editor.md](business-editor.md).

## How the script is read

The editor reads the text as a list of turns: each turn has an actor and the text the actor says. The three formats give the same list for the same dialogue. The app detects the format from the first meaningful line and shows it in the editor; the owner can override the detection. Changing the format rewrites the text into the new format, keeping the same turns and marks.

| Format | Detected when the first line is | Example of a turn |
|---|---|---|
| Plain text | anything else | `Andrea: Good morning.` |
| YAML | `discussion:` | `- Andrea: Good morning.` |
| XML | starts with `<` | `<Andrea>Good morning.</Andrea>` |

## Actors

- An actor name starts with a letter and contains only letters, digits, `-` and `_`.
- Names are matched ignoring case: `andrea` is the actor `Andrea`.
- `discussion` and names that start with `xml` are reserved.
- Every name used in the script must be an actor of the episode. Add actors in the sidebar first.

## Plain text

- A turn starts with `Name:` at the start of a line, where `Name` is a configured actor.
- Other lines continue the previous turn.
- A blank line starts a new paragraph, which is read with a longer pause.
- Text before any name is read by the first actor of the list.
- A line that looks like a turn with an unknown name is underlined as a warning; the text is still read by the previous actor.

```example
Andrea: [cheerful] Welcome back to the podcast.
Beatrice: Thank you, Andrea. Today we talk about voices.
Andrea: [questioning] Where do we start?
Beatrice: [overlap] [tender] Let me tell you about my first recording.
```

## YAML

- The first line is `discussion:`.
- Each turn is a list item: `- Name`, with the text indented on the lines below, or `- Name: text` on one line.
- A `|` or `>` after the name announces a block of text on the following lines.
- Lines that start with `#` are comments.

```example
discussion:
    - Andrea: [cheerful] Good morning, Beatrice. How did the recording go?
    - Beatrice: [interrupt] [excited] It went really well, I finished all the sentences!
    - Andrea
        Then we can start the episode.
```

## XML

- The text is inside one `<discussion>` element.
- Each turn is an element named after the actor: `<Andrea>text</Andrea>`.
- Marks and emotion tags are attributes of the actor's tag: `overlap="yes"`, `interrupt="yes"` or `emotion="cheerful"`.
- The characters `<`, `>`, `&`, `"` and `'` are written as `&lt;`, `&gt;`, `&amp;`, `&quot;` and `&apos;`.

```example
<discussion>
    <Andrea emotion="angry">That is not what we agreed.</Andrea>
    <Beatrice interrupt="yes">Wait, let me explain, and then you decide.</Beatrice>
</discussion>
```

## Overlap and interruption

- `[overlap]` makes the turn start while the previous turn is still speaking. Both voices play together, and the earlier one is lowered by 6 dB while they overlap.
- `[interrupt]` makes the turn cut the previous voice off at that point, with a short fade of about 20 ms.
- In plain text and YAML the mark goes at the start of the turn's text. In XML it is the attribute `overlap="yes"` or `interrupt="yes"`.
- A turn has one of the two marks, not both.
- The first turn of the script cannot overlap or interrupt anything: delete its mark.

## Emotion tags

An emotion tag sets the emotional style of a turn. It is one of these eleven tags, written in square brackets at the start of the turn's text:

- `[neutral]`: plain narration
- `[cheerful]`
- `[serious]`
- `[sad]`
- `[angry]`
- `[surprised]`
- `[tender]`
- `[questioning]`
- `[excited]`
- `[whispered]`
- `[laughing]`

Rules:

- Tags are matched ignoring case: `[Cheerful]` is `[cheerful]`.
- A turn has at most one emotion tag. Write it after the mark if there is one: `[interrupt] [cheerful] That is wonderful.`
- In XML the tag is the attribute `emotion="cheerful"` on the actor's tag.
- A turn without a tag is rendered as before the tags existed.
- The tag belongs to the turn, so the same dialogue gives the same turns in the three formats.
- The tag changes the audio for an actor with a trained voice model. For an actor with a voice described in words (no trained model) the tag does not yet change the audio: that voice is rendered as a copy of its preview clip. How clearly a voice shows the emotion is judged by listening.

Any other word in square brackets at the start of a turn is an error (see below).

## Errors and fixes

The app shows each problem next to its line and waits until each error is fixed before it encodes the episode. A warning does not stop the encoding.

| Message (shortened) | Fix |
|---|---|
| `unknown actor 'X': use one of ... or add it in the sidebar` | Write one of the actors' names, or add the actor in the sidebar. |
| `unknown emotion tag '[x]': use one of neutral, cheerful, ...` | Use one of the eleven tags above, spelled as listed. |
| `a turn has one emotion: keep only one emotion tag` | Keep one tag per turn. |
| `a turn either overlaps or interrupts: keep only one of the two marks` | Keep `[overlap]` or `[interrupt]`. |
| `the first turn has nobody to overlap or interrupt: delete the mark` | Delete the mark of the first turn. |
| `write overlap="yes", or delete it` (XML) | Write the attribute value as `"yes"`, or delete the attribute. |
| `X says nothing here: write the text or delete the turn` (warning) | Write the text of the turn, or delete the turn. |
| `there is no actor to read this: add one in the sidebar` | Add an actor first. |
| `the first line must be 'discussion:'` (YAML) | Write `discussion:` as the first line. |
| `start a turn with '- Name', then indent its text below the name` (YAML) | Start each turn with `- Name` and indent its text below it. |
| `the text must start with <discussion>` or `must be inside one <discussion> element` (XML) | Wrap all the turns in one `<discussion>` element. |
| `the XML is broken (...): check that every tag is closed` | Close every tag, for example `</Andrea>` and `</discussion>`. |
| `unknown entity '&name;': write '&amp;' for &` | Write the character as the entity listed above. |
| `the text is larger than 1 MB: split the episode` | Split the episode into several texts. |
| `more than 5000 turns: split the episode` | Split the episode into several texts. |

## Generating a script with a text tool

A text-generation tool can write the script. Give it the prompt below, changed where needed, and paste the answer into the editor. Then read the errors the editor shows and fix them by hand.

```text
Write a podcast script for two speakers, Andrea and Beatrice, in English. Use only these actor names: Andrea, Beatrice.
Write one turn per line, in plain text, in this form: Name: text
You may start a turn with an overlap or interruption mark, and you may add one emotion tag to a turn. Use only these marks and tags:
[overlap] or [interrupt] (at most one of them per turn, and never in the first turn of the script),
and one of these emotion tags: [neutral] [cheerful] [serious] [sad] [angry] [surprised] [tender] [questioning] [excited] [whispered] [laughing].
Write the emotion tag after the mark if there is one.
Do not write any other word in square brackets, no stage directions, no headings and no comments.
Leave an empty line between paragraphs. Write the script only, with no text before or after it.
Topic: <the subject of the episode>
```

An example of the output the prompt should give, which the app reads without errors:

```example
Andrea: [cheerful] Welcome back to the podcast. Today we talk about voices.
Beatrice: Thank you, Andrea. Let me start with a question.
Andrea: [questioning] Can a machine learn a voice from a few recordings?
Beatrice: [overlap] [excited] Yes, and the result is closer than you would expect!
Andrea: [serious] Then the material you record matters a great deal.
```
