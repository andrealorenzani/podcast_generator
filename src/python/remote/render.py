# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
"""Rendering on the rented GPU: the listed lines, one voice at a time. No training."""

import os

import status


def render(settings):
    import torch

    import speech

    os.makedirs("out/clips", exist_ok=True)
    lines = settings["lines"]
    done = 0
    for index, request in enumerate(settings["voices"]):
        status.report(stage=f"loading voice {index + 1}", progress=done / max(1, len(lines)))
        voice = speech.Voice(request)
        for line in (item for item in lines if item["voice"] == index):
            voice.speak(
                line["text"],
                line["language"],
                line["seed"],
                f"out/clips/{line['key']}.wav",
                style=line,
            )
            done += 1
            status.report(stage=f"speaking ({done} of {len(lines)})", progress=done / len(lines))
        del voice
        torch.cuda.empty_cache()


if __name__ == "__main__":
    status.run(render)
