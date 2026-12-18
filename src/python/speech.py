# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
"""Loading the pinned models and speaking with a voice. Used on the laptop by worker.py
and on a rented machine by the remote scripts."""

import hashlib
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))


def manifest():
    with open(os.path.join(HERE, "models.json"), encoding="utf-8") as file:
        return json.load(file)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        for block in iter(lambda: file.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def fetch(model):
    """Downloads a model at its pinned revision, checks the weights, returns its folder."""
    from huggingface_hub import snapshot_download

    pinned = manifest()[model]
    folder = snapshot_download(model, revision=pinned["revision"])
    checked = os.path.join(folder, ".checked")
    if not os.path.exists(checked):
        for name, expected in pinned["sha256"].items():
            if sha256(os.path.join(folder, name)) != expected:
                raise RuntimeError(f"{model}: {name} does not match its checksum")
        open(checked, "w").close()
    return folder


class Recogniser:
    """Writes down what is said in a recording, on the processor of the laptop."""

    def __init__(self):
        from faster_whisper import WhisperModel

        self.model = WhisperModel(
            fetch("Systran/faster-whisper-base"), device="cpu", compute_type="int8"
        )

    def hear(self, path, language):
        segments, _ = self.model.transcribe(path, language=language)
        return " ".join(segment.text.strip() for segment in segments)


class Voice:
    """One loaded voice. `request` is the load message of the app."""

    def __init__(self, request):
        import torch
        from qwen_tts import Qwen3TTSModel

        self.kind = request["kind"]
        self.speaker = request.get("speaker")
        self.description = request.get("description")
        path = request["model_dir"] if self.kind == "trained" else fetch(request["model"])
        cuda = torch.cuda.is_available()
        self.model = Qwen3TTSModel.from_pretrained(
            path,
            device_map="cuda:0" if cuda else "cpu",
            dtype=torch.bfloat16 if cuda else torch.float32,
            attn_implementation="sdpa",
        )
        self.prompt = None
        self.base = None
        self.styles = {}
        if self.kind == "cloned":
            self.prompt = self.model.create_voice_clone_prompt(
                ref_audio=request["reference"], ref_text=request["reference_text"]
            )

    def styled(self, style):
        """The base model and prompt that imitate the reference clip of a style, or None.
        `style` is a render request or a line of a job: "reference" is the clip of the
        emotional style of the line (REQ-144). Loaded once per clip."""
        if not style or not style.get("reference"):
            return None
        key = style["reference"]
        if key not in self.styles:
            import torch
            from qwen_tts import Qwen3TTSModel

            if self.base is None:
                cuda = torch.cuda.is_available()
                self.base = Qwen3TTSModel.from_pretrained(
                    fetch(style["reference_model"]),
                    device_map="cuda:0" if cuda else "cpu",
                    dtype=torch.bfloat16 if cuda else torch.float32,
                    attn_implementation="sdpa",
                )
            self.styles[key] = self.base.create_voice_clone_prompt(
                ref_audio=key, ref_text=style["reference_text"]
            )
        return self.base, self.styles[key]

    def speak(self, text, language, seed, out, style=None):
        """Generates one sentence into the WAV file `out`. `style` may carry the
        "emotion" of the line and the clip that shows it."""
        import soundfile
        import torch

        torch.manual_seed(seed % (2**63))
        emotion = (style or {}).get("emotion")
        clip = self.styled(style) if self.kind == "trained" else None
        if clip is not None:
            base, prompt = clip
            waves, rate = base.generate_voice_clone(
                text=text, language=language, voice_clone_prompt=prompt
            )
        elif self.kind == "trained":
            waves, rate = self.model.generate_custom_voice(
                text=text, speaker=self.speaker, language=language
            )
        elif self.kind == "cloned":
            waves, rate = self.model.generate_voice_clone(
                text=text, language=language, voice_clone_prompt=self.prompt
            )
        else:
            instruct = f"{self.description}, {emotion}" if emotion else self.description
            waves, rate = self.model.generate_voice_design(
                text=text, instruct=instruct, language=language
            )
        soundfile.write(out, waves[0], rate, subtype="PCM_16")
