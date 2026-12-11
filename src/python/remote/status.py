# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
"""Progress of a remote job, read by the app through `out/status.json`."""

import json
import os
import sys
import traceback

sys.path.insert(0, os.getcwd())

state = {"stage": "starting", "progress": 0.0, "done": False, "error": None, "misreads": []}


def report(**changes):
    state.update(changes)
    with open("out/status.tmp", "w", encoding="utf-8") as file:
        json.dump(state, file)
    os.replace("out/status.tmp", "out/status.json")


def run(job):
    """Runs `job(settings)`, reporting success or the reason of the failure."""
    try:
        with open("job.json", encoding="utf-8") as file:
            job(json.load(file))
        report(stage="finished", progress=1.0, done=True)
    except Exception as error:
        traceback.print_exc()
        report(error=f"{type(error).__name__}: {error}")
        sys.exit(1)
