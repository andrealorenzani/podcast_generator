#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
# Runs on the rented machine: installs the locked packages, then the job.
set -uo pipefail
cd "$(dirname "$0")/.."
export HF_HOME=/workspace/models
mkdir -p out
echo '{"stage": "installing the software", "progress": 0.0}' > out/status.json
# The time the job ended: the machine waits this long for the download.
if ! python3 -m pip install --require-hashes -r remote/requirements.txt; then
  date +%s > ready
  echo '{"stage": "installing the software", "error": "the packages could not be installed"}' > out/status.json
  exit 1
fi
mode=$(python3 -c 'import json; print(json.load(open("job.json"))["mode"])')
case "$mode" in
  train) exec python3 remote/train.py ;;
  render) exec python3 remote/render.py ;;
  *) date +%s > ready; echo '{"stage": "starting", "error": "unknown job"}' > out/status.json; exit 1 ;;
esac
