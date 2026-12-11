#!/usr/bin/env bash
# Runs a build or test command in its own control group with a memory limit, so a runaway
# process is killed alone and does not take the terminal with it.
#   scripts/limited.sh <command> [args...]
#   BUILD_MEMORY_MAX=10G scripts/limited.sh <command>   another limit (default 7G, no swap)
# On CI (CI=true, a throwaway machine) and inside a limited command it runs the command as it is.
# Where no limit can be set it runs nothing.
set -euo pipefail
[[ $# -gt 0 ]] || { echo "usage: scripts/limited.sh <command> [args...]" >&2; exit 2; }
if [[ -n ${MEMORY_LIMITED:-} || ${CI:-} == true ]]; then exec "$@"; fi
max=${BUILD_MEMORY_MAX:-7G}
scope=(systemd-run --user --scope --quiet -p "MemoryMax=$max" -p MemorySwapMax=0 --)
if ! "${scope[@]}" true 2>/dev/null; then
  echo "limited.sh: cannot limit memory here (needs systemd-run --user): nothing was run" >&2
  exit 3
fi
export MEMORY_LIMITED=1
exec "${scope[@]}" "$@"
