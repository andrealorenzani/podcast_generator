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
#   append <record> <speaker> <to> <kind> <emotion> <text> [after]   record one turn; prints n=<turn>
#          kind: speak | interrupt | overlap | close; emotion: a script-guide tag or -; any length
#          after (interrupt and overlap only): words of the previous turn where the cut-in comes
#   words <record>                                     words heard so far
#   tally <record>                                     turns, words and cut-ins of each actor
#   status <record> <minutes>                          continue | wrap | force-close
#   script <record> <out-file>                         write the plain-text script (never overwrites)
#   check-script <script> <actors-dir>                 check the script against the script guide
#   check-privacy [root]                               the secret folder is ignored and untracked
#
# Exit codes: 0 ok, 1 refusal (the message names the input), 2 usage.
set -u

WORDS_PER_MINUTE=130
TAGS="neutral cheerful serious sad angry surprised tender questioning excited whispered laughing"
NAME_RE='^[A-Za-z][A-Za-z0-9_-]*$'

usage() { sed -n '5,20p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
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

# Number of words of $1 up to the end of the first place where the words of $2 appear (0: nowhere).
# Case and punctuation are ignored.
anchor_words() {
  T="$1" A="$2" awk 'BEGIN {
    n = split(ENVIRON["T"], t, " "); m = split(ENVIRON["A"], a, " ")
    for (i = 1; i <= n; i++) { x = tolower(t[i]); gsub(/[[:punct:]]/, "", x); t[i] = x }
    for (i = 1; i <= m; i++) { x = tolower(a[i]); gsub(/[[:punct:]]/, "", x); a[i] = x }
    for (i = 1; m > 0 && i + m - 1 <= n; i++) {
      for (j = 1; j <= m && t[i + j - 1] == a[j]; j++) ;
      if (j > m) { print i + m - 1; exit }
    }
    print 0
  }'
}

cmd_append() {
  [ $# -eq 6 ] || [ $# -eq 7 ] || usage
  local rec="$1" who="$2" to="$3" kind="$4" emo="$5" text="$6" after="${7:-}"
  valid_name "$who" || refuse "speaker '$who': not a valid actor name"
  [ "$to" = all ] || valid_name "$to" || refuse "addressee '$to': an actor name or all"
  case "$kind" in speak | interrupt | overlap | close) ;; *) refuse "kind '$kind': speak, interrupt, overlap or close" ;; esac
  [ "$emo" = - ] || is_tag "${emo,,}" || refuse "emotion '$emo': one of $TAGS, or -"
  case "$text" in *$'\n'* | *$'\t'* | *'['* | *']'*) refuse "sentence: one line, no tab and no square brackets" ;; esac
  [ "$(printf '%s' "$text" | wc -w)" -ge 1 ] || refuse "sentence: it is empty"
  local turn=1 at=""
  [ ! -f "$rec" ] || turn=$(( $(grep -c '^[0-9]' "$rec") + 1 ))
  if [ "$kind" = interrupt ] || [ "$kind" = overlap ]; then
    [ "$turn" -gt 1 ] || refuse "the first turn cannot $kind anything"
    [ -n "$after" ] || refuse "after: say after which words of the previous turn the $kind comes"
    local prev_who prev_kind prev_text
    IFS=$'\t' read -r prev_who prev_kind prev_text < <(tail -n 1 "$rec" | awk -F'\t' -v OFS='\t' '{ print $2, $4, $6 }')
    [ "${prev_who,,}" != "${who,,}" ] || refuse "$who cannot $kind their own turn"
    [ "$prev_kind" != overlap ] || refuse "an overlap cannot be cut into: record this as speak"
    at=$(anchor_words "$prev_text" "$after")
    [ "$at" -ge 1 ] || refuse "after: '$after' is not in the previous turn"
    [ "$at" -lt "$(printf '%s' "$prev_text" | wc -w)" ] || refuse "after: the cut-in must come before the last word"
  elif [ -n "$after" ]; then
    refuse "after: only an interrupt or an overlap has it"
  fi
  mkdir -p "$(dirname "$rec")"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$turn" "$who" "$to" "$kind" "${emo,,}" "$text" "$at" >>"$rec"
  echo "n=$turn"
}

# One line per turn: speaker, words heard, kind. An interrupted turn is heard up to the cut.
heard() {
  awk -F'\t' '/^[0-9]/ {
      n++; who[n] = $2; kind[n] = $4; count[n] = split($6, w, " ")
      if ($4 == "interrupt" && $7 != "") count[n - 1] = $7
    }
    END { for (i = 1; i <= n; i++) print who[i] "\t" count[i] "\t" kind[i] }' "$1"
}

cmd_words() {
  [ $# -eq 1 ] || usage
  [ -f "$1" ] || { echo 0; return; }
  heard "$1" | awk -F'\t' '{ n += $2 } END { print n + 0 }'
}

cmd_tally() {
  [ $# -eq 1 ] || usage
  [ -s "$1" ] || refuse "record '$1': it is empty or missing"
  heard "$1" | awk -F'\t' '
      !($1 in turns) { order[++names] = $1 }
      { turns[$1]++; words[$1] += $2 }
      $3 == "interrupt" { made[$1]++; cut[last]++ }
      $3 == "overlap" { over[$1]++; talked[last]++ }
      { last = $1 }
      END { for (i = 1; i <= names; i++) { a = order[i]
        printf "%s turns=%d words=%d interrupted_others=%d was_interrupted=%d overlapped_others=%d was_overlapped=%d\n",
          a, turns[a], words[a], made[a], cut[a], over[a], talked[a] } }'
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

# The app starts an overlapping or interrupting turn at the middle of the turn before it. So a turn
# that was cut into is split: the last piece before the cut-in has its middle where the cut-in comes.
# An interrupted turn loses what follows that piece; an overlapped one says it afterwards.
cmd_script() {
  [ $# -eq 2 ] || usage
  [ -s "$1" ] || refuse "record '$1': it is empty or missing"
  [ ! -e "$2" ] || refuse "'$2' exists: an episode is never overwritten"
  mkdir -p "$(dirname "$2")"
  awk -F'\t' '
    function piece(from, to,    i, s) { for (i = from; i <= to; i++) s = s (s == "" ? "" : " ") w[i]; return s }
    function say(r, from, to, first,    line) {
      line = who[r] ": "
      if (first && r > 1 && (kind[r] == "interrupt" || kind[r] == "overlap")) line = line "[" kind[r] "] "
      if (emo[r] != "-" && emo[r] != "") line = line "[" emo[r] "] "
      print line piece(from, to)
    }
    /^[0-9]/ { r++; who[r] = $2; kind[r] = $4; emo[r] = $5; text[r] = $6; at[r] = $7 }
    END {
      for (i = 1; i <= r; i++) {
        n = split(text[i], w, " "); k = (i < r) ? at[i + 1] + 0 : 0; rest = ""
        if (k == 0) say(i, 1, n, 1)
        else {
          s = 2 * k - n; if (s < 0) s = 0
          e = 2 * k - s
          # no scrap of one or two words before the piece: the cut comes a word early instead
          if (s > 0 && s < 3) { s = 0; e = n }
          if (s > 0) say(i, 1, s, 1)
          say(i, s + 1, e, s == 0)
          if (kind[i + 1] == "overlap" && e < n) rest = piece(e + 1, n)
        }
        if (held != "") { print held; held = "" }
        if (rest != "") held = who[i] ": " ((emo[i] != "-" && emo[i] != "") ? "[" emo[i] "] " : "") rest
      }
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
  tally) cmd_tally "$@" ;;
  status) cmd_status "$@" ;;
  script) cmd_script "$@" ;;
  check-script) cmd_check_script "$@" ;;
  check-privacy) cmd_check_privacy "$@" ;;
  *) usage ;;
esac
