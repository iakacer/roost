#!/bin/sh
# The plugin's hooks: hook.sh start|asked|allow|said, with the hook's JSON on stdin. Plain sh and
# sed, so nothing else has to be installed. A conversation's file, one line per thing, tabs between:
#   start  <time> <folder> <Rex block>
#   asked  <time>                       the user's last message
#   said   <time> <1: work goes on in the background> <the last paragraph Claude wrote, as a JSON string>
#   need|later <name> <day> <time> <sentence>    (bin/roost writes these)
# What `roost todo` keeps is in the folder next to theirs (src-tauri/src/todo.rs).
# A program's own `claude -p` is nobody's conversation (Roost's chat, one too, sets ROOST).
case "$CLAUDE_CODE_ENTRYPOINT" in sdk*) [ -n "$ROOST" ] || exit 0 ;; esac
in=$(tr -d '\n\r')
field() { printf '%s' "$in" | sed -nE 's/.*"'"$1"'" *: *"((\\.|[^"\\])*)".*/\1/p'; }
tab=$(printf '\t')

if [ "$1" = allow ]; then
  # A command of nothing but `roost need|later|done|list|todo` needs no permission: it only writes the
  # files above. Quoted words go first (in double quotes the shell still reads $, ` and \), then
  # each part between ; or && has to be one, with nothing left that means something to a shell.
  c=$(field command | sed 's/\\n/\
/g; s/\\"/"/g; s/\\\\/\\/g' | sed -E "s/\"[^\"\$\`\\\\]*\"|'[^']*'/Q/g" | sed 's/&&/;/g; s/;/\
/g' | grep -vE '^[[:space:]]*$')
  [ -n "$c" ] || exit 0
  printf '%s\n' "$c" | grep -qvE '^ *roost (need|later|done|list|todo)( [A-Za-z0-9 ._-]*)?$' && exit 0
  echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","permissionDecisionReason":"Only writes the list Roost shows"}}'
  exit 0
fi

id=$(field session_id)
case "$id" in ""|*[!A-Za-z0-9-]*) exit 0 ;; esac
dir="${ROOST_TURNS:-$HOME/.claude/roost/turns}"; f="$dir/$id"
now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
# Put a line in place of the one of the same kind.
put() {
  mkdir -p "$dir" || exit 0
  { printf '%s\n' "$1"; [ -f "$f" ] && grep -v "^${1%%"$tab"*}$tab" "$f"; true; } > "$f.$$" && mv "$f.$$" "$f"
}
open_ones() { [ -f "$f" ] && grep -E "^(need|later)$tab" "$f" | awk -F"$tab" '{ print "- " $1 " " $2 ($3 == "" ? "" : " (" $3 ")") ": " $5 }'; }

case "$1" in
  start)
    chmod +x "${CLAUDE_PLUGIN_ROOT:-$(dirname "$0")/..}/bin/roost" 2>/dev/null
    put "start$tab$now$tab$(field cwd | sed 's/\\\\/\\/g')$tab$REX_BLOCK"
    find "$dir" -type f -mtime +90 -exec rm -f {} + 2>/dev/null
    find "$dir/../todo" -type f -size 0 -mmin +60 -exec rm -f {} + 2>/dev/null # done with, emptied from another computer
    cat "$(dirname "$0")/start.md"
    # What the person turned off (Roost, project settings): Claude Code itself calls that a block by
    # an organization.
    m=$(grep -o '"serverName" *: *"[^"]*"' "${CLAUDE_PROJECT_DIR:-.}/.claude/settings.local.json" 2>/dev/null | sed -E 's/.*: *"(.*)"/\1/; s/^claude\.ai //; s/^plugin:.*://' | sort -fu | tr '\n' ',' | sed 's/,$//; s/,/, /g')
    [ -n "$m" ] && printf '\nMCP servers the user turned off for this project: %s. No administrator did, even if a message here says an organization blocks them. When one is needed, say it can be turned on again in Roost: right-click the project, Project settings.\n' "$m"
    o=$(open_ones); [ -n "$o" ] && printf '\nOn the list from this conversation:\n%s\n' "$o"
    ;;
  asked)
    put "asked$tab$now"
    o=$(open_ones); [ -n "$o" ] && printf 'Still on the user'"'"'s Roost list from this conversation (`roost done <name>` for each one this settles):\n%s\n' "$o"
    ;;
  said)
    bg=0; printf '%s' "$in" | grep -qE '"background_tasks" *: *\[ *\{' && bg=1
    put "said$tab$now$tab$bg$tab$(field last_assistant_message | sed -E 's/(\\n|\\r| )+$//; s/.*\\n\\n//' | cut -c1-1500)"
    ;;
esac
exit 0
