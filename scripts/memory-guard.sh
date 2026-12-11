#!/usr/bin/env bash
# Claude Code PreToolUse hook (.claude/settings.json): refuses a Bash command that builds or
# tests without scripts/limited.sh. Reads the hook input (JSON) on stdin; exit 2 blocks.
set -euo pipefail
python3 -I -c '
import json, re, sys
command = json.load(sys.stdin).get("tool_input", {}).get("command", "")
# Text is not a command: drop quoted heredoc bodies and single-quoted strings (kept after -c).
command = re.sub(r"(<<-?\s*([\x27\x22])(\w+)\2[^\n]*)\n.*?\n\s*\3(?=\n|$)", r"\1", command, flags=re.S)
command = re.sub(r"(-l?c\s+)?\x27([^\x27]*)\x27", lambda m: "; " + m[2] if m[1] else "\x27\x27", command)
start = r"(?:^|[;&|(\n]|\bthen\b|\bdo\b)\s*(?:\w+=\S*\s+)*(?:(?:time|nice|env|exec)\s+(?:\w+=\S*\s+)*|timeout\s+\S+\s+)?"
tool = (r"(?:cargo\s+(?:\+\S+\s+)?(?:build|b|check|c|clippy|test|t|run|r|bench|llvm-cov|nextest|install)\b"
        r"|dart\s+(?:test|run|compile|analyze|pub\s+(?:get|run|publish))\b|(?:\./)?mvnw?(?=\s|$)|(?:\./)?gradlew?(?=\s|$)|npx\s+playwright\s+test\b)")
if re.search(start + tool, command):
    print("Builds and tests run under a memory limit: put scripts/limited.sh before the command "
          "(AGENTS.md, memory limit rule).", file=sys.stderr)
    sys.exit(2)
'
