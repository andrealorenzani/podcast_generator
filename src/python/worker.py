# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
"""The speech engine of the laptop: one JSON object per line in, one per line out.

Requests: {"cmd": "ping"}
          {"cmd": "load", "kind": "trained" | "cloned" | "design", ...}
          {"cmd": "render", "text": ..., "language": ..., "seed": ..., "out": ...,
           optional "emotion", "reference", "reference_text", "reference_model"}
          {"cmd": "transcribe", "audio": ..., "language": "it" | "en"}
Answers:  {"ok": true, "peak_memory_mb": ...} (with "text" after "transcribe")
          or {"ok": false, "error": ...}
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def peak_memory_mb():
    try:
        import resource
    except ImportError:
        return None
    peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    # Kilobytes on Linux, bytes on macOS.
    return peak // (1024 * 1024) if sys.platform == "darwin" else peak // 1024


def main():
    # Libraries print to standard output: keep it for the answers only.
    answers = os.fdopen(os.dup(1), "w", encoding="utf-8")
    os.dup2(2, 1)
    voice = None
    recogniser = None
    for line in sys.stdin:
        try:
            extra = {}
            request = json.loads(line)
            command = request["cmd"]
            if command == "load":
                import speech

                voice = speech.Voice(request)
            elif command == "render":
                if voice is None:
                    raise RuntimeError("no voice is loaded")
                voice.speak(
                    request["text"], request["language"], request["seed"], request["out"],
                    style=request,
                )
            elif command == "transcribe":
                import speech

                if recogniser is None:
                    recogniser = speech.Recogniser()
                extra["text"] = recogniser.hear(request["audio"], request["language"])
            elif command != "ping":
                raise RuntimeError(f"unknown command: {command}")
            answer = {"ok": True, "peak_memory_mb": peak_memory_mb(), **extra}
        except Exception as error:  # every failure goes back to the app
            answer = {"ok": False, "error": f"{type(error).__name__}: {error}"}
        answers.write(json.dumps(answer) + "\n")
        answers.flush()


if __name__ == "__main__":
    main()
