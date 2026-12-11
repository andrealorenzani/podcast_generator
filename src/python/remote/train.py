# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
"""Training on the rented GPU: transcript check, data preparation, fine-tuning with the
upstream scripts (one checkpoint per epoch), test sentences, checksums."""

import difflib
import json
import os
import re
import shutil
import subprocess
import sys

import status

RESULTS = "out/results"


def read_lines(path):
    with open(path, encoding="utf-8") as file:
        return [json.loads(line) for line in file if line.strip()]


def words(text):
    return re.findall(r"\w+", text.lower())


def check_transcripts(clips):
    """Reports the clips whose speech does not match the script they should read."""
    from faster_whisper import WhisperModel

    import speech

    model = WhisperModel(speech.fetch("Systran/faster-whisper-large-v3"), device="cuda",
                         compute_type="float16")
    misreads = []
    for clip in clips:
        language = "it" if clip["language"] == "Italian" else "en"
        segments, _ = model.transcribe(clip["audio"], language=language)
        heard = " ".join(segment.text for segment in segments)
        # Digits and words differ in writing, so only large differences count.
        if difflib.SequenceMatcher(None, words(clip["text"]), words(heard)).ratio() < 0.6:
            misreads.append(f"{clip['audio']}: expected \"{clip['text']}\", heard \"{heard.strip()}\"")
    return misreads


def script(name, *arguments):
    subprocess.run([sys.executable, os.path.join("finetuning", name), *arguments], check=True)


def render_samples(checkpoint, name, settings):
    import torch

    import speech

    voice = speech.Voice({"kind": "trained", "model_dir": checkpoint, "speaker": settings["speaker"]})
    samples = []
    for index, sentence in enumerate(settings["test_sentences"]):
        path = f"samples/{name}-{index}.wav"
        voice.speak(sentence["text"], sentence["language"], 1, os.path.join(RESULTS, path))
        samples.append(path)
    del voice
    torch.cuda.empty_cache()
    return samples


def train(settings):
    import speech

    status.report(stage="downloading the models", progress=0.05)
    base = speech.fetch(settings["base_model"])
    tokenizer = speech.fetch("Qwen/Qwen3-TTS-Tokenizer-12Hz")

    status.report(stage="checking the transcripts", progress=0.15)
    clips = read_lines("train_raw.jsonl") + read_lines("holdout.jsonl")
    status.report(misreads=check_transcripts(clips))

    status.report(stage="preparing the data", progress=0.25)
    script("prepare_data.py", "--device", "cuda:0", "--tokenizer_model_path", tokenizer,
           "--input_jsonl", "train_raw.jsonl", "--output_jsonl", "train_with_codes.jsonl")

    status.report(stage="training", progress=0.35)
    epochs = int(settings["epochs"])
    script("sft_12hz.py", "--init_model_path", base, "--output_model_path", "out/train",
           "--train_jsonl", "train_with_codes.jsonl",
           "--batch_size", str(settings["batch_size"]), "--lr", str(settings["learning_rate"]),
           "--num_epochs", str(epochs), "--speaker_name", settings["speaker"])

    os.makedirs(os.path.join(RESULTS, "samples"), exist_ok=True)
    # The last checkpoints are the ones worth comparing.
    keep = range(max(0, epochs - int(settings["keep_checkpoints"])), epochs)
    checkpoints = []
    for count, epoch in enumerate(keep):
        name = f"checkpoint-epoch-{epoch}"
        status.report(stage=f"testing {name}", progress=0.8 + 0.15 * count / len(keep))
        target = os.path.join(RESULTS, name)
        shutil.move(os.path.join("out/train", name), target)
        files = []
        for root, _, names in os.walk(target):
            for file_name in names:
                path = os.path.join(root, file_name)
                files.append({"path": os.path.relpath(path, target), "sha256": speech.sha256(path)})
        checkpoints.append({"name": name, "files": files,
                            "samples": render_samples(target, name, settings)})
    with open(os.path.join(RESULTS, "results.json"), "w", encoding="utf-8") as file:
        json.dump({"checkpoints": checkpoints}, file)


if __name__ == "__main__":
    status.run(train)
