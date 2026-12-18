#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
#
# Helper of /generate-episode (the documenter loop). It checks the inputs, keeps the discussion
# record, measures the length and writes the script. It never reads an actor file's content.
#
#   inputs <minutes> <actors-dir> <topic> <actor>...   check the request; prints host=<Name>
#   actors <actors-dir> <actor>...                     check the actors; prints host=<Name>
#   slug <dir> <topic>                                 free file-name stem for the topic
#   append <record> <speaker> <to> <kind> <emotion> <sentence>   record one turn; prints n=<turn>
#          kind: speak | interrupt | overlap | close; emotion: a script-guide tag or -
#   words <record>                                     words spoken so far
#   status <record> <minutes>                          continue | wrap | force-close
#   script <record> <out-file>                         write the plain-text script (never overwrites)
#   check-script <script> <actors-dir>                 check the script against the script guide
#   check-privacy [root]                               the secret folder is ignored and untracked
#
# Exit codes: 0 ok, 1 refusal (the message names the input), 2 usage.
set -u

WORDS_PER_MINUTE=130
MAX_SENTENCE_WORDS=60
TAGS="neutral cheerful serious sad angry surprised tender questioning excited whispered laughing"
NAME_RE='^[A-Za-z][A-Za-z0-9_-]*$'

usage() { sed -n '5,17p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
refuse() { echo "refused: $*" >&2; exit 1; }
is_tag() { case " $TAGS " in *" $1 "*) return 0 ;; esac; return 1; }
valid_name() {
  [[ "$1" =~ $NAME_RE ]] || return 1
  local low="${1,,}"
  [[ "$low" != discussion && "$low" != xml* ]]
}

cmd_actors() {
  [ $# -ge 3 ] || refuse "actors: at least two actors are needed"
  local dir="$1"; shift
  [ -d "$dir" ] || refuse "actors folder '$dir' does not exist"
  local seen=" " a
  for a in "$@"; do
    valid_name "$a" || refuse "actor '$a': a name starts with a letter and has only letters, digits, - and _"
    case "$seen" in *" ${a,,} "*) refuse "actor '$a' is listed twice" ;; esac
    seen="$seen${a,,} "
    [ -f "$dir/$a.actor.md" ] || refuse "actor '$a': no file $a.actor.md in the actors folder"
  done
  echo "host=$1"
}

cmd_inputs() {
  [ $# -ge 5 ] || refuse "inputs: needs minutes, actors folder, topic and at least two actors"
  local minutes="$1" dir="$2" topic="$3"; shift 3
  [[ "$minutes" =~ ^[0-9]+$ ]] && [ "$((10#$minutes))" -ge 1 ] && [ "$((10#$minutes))" -le 180 ] \
    || refuse "minutes '$minutes': a whole number from 1 to 180"
  local n; n=$(printf '%s' "$topic" | wc -w)
  [ "$n" -ge 30 ] || refuse "topic: the prompt has $n words, write at least 30 (a detailed topic)"
  cmd_actors "$dir" "$@"
}

cmd_slug() {
  [ $# -eq 2 ] || usage
  local dir="$1" base
  base=$(printf '%s' "$2" | iconv -f utf-8 -t ascii//TRANSLIT 2>/dev/null | tr '[:upper:]' '[:lower:]' \
    | tr -cs 'a-z0-9' '-' | sed 's/^-*//; s/-*$//')
  # a short stem: the first words, at most 60 characters
  base=$(printf '%s' "$base" | cut -d- -f1-8 | cut -c1-60 | sed 's/-*$//')
  [ -n "$base" ] || base=episode
  local slug="$base" i=2
  while [ -e "$dir/$slug.txt" ] || [ -e "$dir/$slug.record.md" ]; do slug="$base-$i"; i=$((i + 1)); done
  echo "$slug"
}

cmd_append() {
  [ $# -eq 6 ] || usage
  local rec="$1" who="$2" to="$3" kind="$4" emo="$5" text="$6"
  valid_name "$who" || refuse "speaker '$who': not a valid actor name"
  [ "$to" = all ] || valid_name "$to" || refuse "addressee '$to': an actor name or all"
  case "$kind" in speak | interrupt | overlap | close) ;; *) refuse "kind '$kind': speak, interrupt, overlap or close" ;; esac
  [ "$emo" = - ] || is_tag "${emo,,}" || refuse "emotion '$emo': one of $TAGS, or -"
  case "$text" in *$'\n'* | *$'\t'* | *'['* | *']'*) refuse "sentence: one line, no tab and no square brackets" ;; esac
  local n; n=$(printf '%s' "$text" | wc -w)
  [ "$n" -ge 1 ] || refuse "sentence: it is empty"
  [ "$n" -le "$MAX_SENTENCE_WORDS" ] || refuse "sentence: $n words, at most $MAX_SENTENCE_WORDS: say it in a shorter sentence"
  mkdir -p "$(dirname "$rec")"
  local turn=1
  [ ! -f "$rec" ] || turn=$(( $(grep -c '^[0-9]' "$rec") + 1 ))
  if [ "$kind" = interrupt ] || [ "$kind" = overlap ]; then
    [ "$turn" -gt 1 ] || refuse "the first turn cannot $kind anything"
  fi
  if [ "$kind" = interrupt ] && [ -f "$rec" ]; then
    # an actor interrupts at most once in 4 turns (ADR-088)
    tail -n 3 "$rec" | awk -F'\t' -v w="${who,,}" 'tolower($2) == w && $4 == "interrupt" { f = 1 } END { exit !f }' \
      && refuse "$who interrupted in the last 3 turns"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$turn" "$who" "$to" "$kind" "${emo,,}" "$text" >>"$rec"
  echo "n=$turn"
}

cmd_words() {
  [ $# -eq 1 ] || usage
  [ -f "$1" ] || { echo 0; return; }
  awk -F'\t' '/^[0-9]/ { n += split($6, w, " ") } END { print n + 0 }' "$1"
}

cmd_status() {
  [ $# -eq 2 ] || usage
  [[ "$2" =~ ^[0-9]+$ ]] && [ "$((10#$2))" -ge 1 ] || refuse "minutes '$2': a whole number"
  local words target
  words=$(cmd_words "$1"); target=$((10#$2 * WORDS_PER_MINUTE))
  local state=continue
  [ $((words * 100)) -ge $((target * 90)) ] && state=wrap
  [ $((words * 100)) -ge $((target * 110)) ] && state=force-close
  echo "$state words=$words target=$target"
}

cmd_script() {
  [ $# -eq 2 ] || usage
  [ -s "$1" ] || refuse "record '$1': it is empty or missing"
  [ ! -e "$2" ] || refuse "'$2' exists: an episode is never overwritten"
  mkdir -p "$(dirname "$2")"
  awk -F'\t' '/^[0-9]/ {
      line = $2 ": "
      if ($1 > 1 && ($4 == "interrupt" || $4 == "overlap")) line = line "[" $4 "] "
      if ($5 != "-" && $5 != "") line = line "[" $5 "] "
      print line $6
    }' "$1" >"$2"
  echo "$2"
}

cmd_check_script() {
  [ $# -eq 2 ] || usage
  [ -s "$1" ] || refuse "script '$1': it is empty or missing"
  local line no=0 name rest
  while IFS= read -r line || [ -n "$line" ]; do
    no=$((no + 1))
    [ -n "$line" ] || continue
    [[ "$line" =~ ^([A-Za-z][A-Za-z0-9_-]*):\ (.*)$ ]] || refuse "line $no: it must be 'Name: text'"
    name="${BASH_REMATCH[1]}"; rest="${BASH_REMATCH[2]}"
    [ -f "$2/$name.actor.md" ] || refuse "line $no: '$name' is not an actor of the folder"
    local marks=0 tags=0 tok
    while [[ "$rest" =~ ^\[([^]]*)\]\ ?(.*)$ ]]; do
      tok="${BASH_REMATCH[1],,}"; rest="${BASH_REMATCH[2]}"
      case "$tok" in
        overlap | interrupt) marks=$((marks + 1)); [ "$no" -gt 1 ] || refuse "line $no: the first turn cannot overlap or interrupt" ;;
        *) is_tag "$tok" && tags=$((tags + 1)) || refuse "line $no: unknown tag [$tok]" ;;
      esac
    done
    [ "$marks" -le 1 ] || refuse "line $no: one mark per turn"
    [ "$tags" -le 1 ] || refuse "line $no: one emotion tag per turn"
    case "$rest" in *'['* | *']'*) refuse "line $no: no square brackets in the text" ;; esac
  done <"$1"
  echo ok
}

cmd_check_privacy() {
  local root="${1:-.}"
  git -C "$root" check-ignore -q podcast_secret_files/episodes/x.txt \
    || refuse "podcast_secret_files/ is not git-ignored"
  local bad
  bad=$(git -C "$root" ls-files | grep -E '(^|/)podcast_secret_files/|\.actor\.md$' | grep -v '^tests/fixtures/' || true)
  [ -z "$bad" ] || refuse "tracked private files: $bad"
  echo ok
}

[ $# -ge 1 ] || usage
sub="$1"; shift
case "$sub" in
  inputs) cmd_inputs "$@" ;;
  actors) cmd_actors "$@" ;;
  slug) cmd_slug "$@" ;;
  append) cmd_append "$@" ;;
  words) cmd_words "$@" ;;
  status) cmd_status "$@" ;;
  script) cmd_script "$@" ;;
  check-script) cmd_check_script "$@" ;;
  check-privacy) cmd_check_privacy "$@" ;;
  *) usage ;;
esac
