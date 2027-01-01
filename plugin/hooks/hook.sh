#!/bin/sh
# The plugin's hooks: hook.sh start|asked|allow|said, with the hook's JSON on stdin. Plain sh and
# sed, so nothing else has to be installed. A conversation's file, one line per thing, tabs between:
#   start  <time> <folder> <Rex block>
#   asked  <time> <size>                the user's last message, and how long the transcript was then
#   said   <time> <1: work goes on in the background> <the last paragraph Claude wrote, as a JSON string>
#   need|later <name> <day> <time> <sentence> <answers, | between>    (bin/roost writes these)
#   ok     <time> <sentence>            what Claude's last piece of work came to
#   told   <time>                       when Claude last reported anything
# What `roost todo` keeps is in the folder next to theirs (src-tauri/src/todo.rs).
# A program's own `claude -p` is nobody's conversation (Roost's chat, one too, sets ROOST).
case "$CLAUDE_CODE_ENTRYPOINT" in sdk*) [ -n "$ROOST" ] || exit 0 ;; esac
in=$(tr -d '\n\r')
field() { printf '%s' "$in" | sed -nE 's/.*"'"$1"'" *: *"((\\.|[^"\\])*)".*/\1/p'; }
tab=$(printf '\t')

if [ "$1" = allow ]; then
  # A command of nothing but `roost need|later|done|ok|list|todo` needs no permission: it only writes the
  # files above. Quoted words go first (in double quotes the shell still reads $, ` and \), then
  # each part between ; or && has to be one, with nothing left that means something to a shell.
  c=$(field command | sed 's/\\n/\
/g; s/\\"/"/g; s/\\\\/\\/g' | sed -E "s/\"[^\"\$\`\\\\]*\"|'[^']*'/Q/g" | sed 's/&&/;/g; s/;/\
/g' | grep -vE '^[[:space:]]*$')
  [ -n "$c" ] || exit 0
  printf '%s\n' "$c" | grep -qvE '^ *roost (need|later|done|ok|list|todo)( [A-Za-z0-9 ._-]*)?$' && exit 0
  echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","permissionDecisionReason":"Only writes the list Roost shows"}}'
  exit 0
fi

why=""; id=$(field session_id)
log=$(field transcript_path | sed 's/\\\\/\//g')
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
    put "asked$tab$now$tab$( { [ -f "$log" ] && wc -c < "$log" || echo 0; } | tr -d ' ')"
    o=$(open_ones); [ -n "$o" ] && printf 'Still on the user'"'"'s Roost list from this conversation (`roost done <name>` for each one this settles):\n%s\n' "$o"
    echo 'If you end this turn with a question, an offer or something for the user to do: `roost need` first. If you did work: `roost ok`.'
    ;;
  said)
    bg=0; printf '%s' "$in" | grep -qE '"background_tasks" *: *\[ *\{' && bg=1
    tail=$(field last_assistant_message | sed -E 's/(\\n|\\r| )+$//; s/.*\\n\\n//' | cut -c1-1500)
    if printf '%s' "$in" | grep -qE '"stop_hook_active" *: *true'; then
      # Held back below, and it has reported now: its last words are the ones from before that.
      was=$(sed -n "s/^said$tab[^$tab]*$tab[^$tab]*$tab//p" "$f" 2>/dev/null); tail=${was:-$tail}
    elif [ $bg = 0 ] && [ -f "$f" ]; then
      # Left with the user, or done, and not on the list: held back once, to put it there.
      asked=$(sed -n "s/^asked$tab\([^$tab]*\).*/\1/p" "$f"); told=$(sed -n "s/^told$tab//p" "$f"); from=$(sed -n "s/^asked$tab[^$tab]*$tab//p" "$f")
      if [ -n "$asked" ] && { [ -z "$told" ] || [ "$(printf '%s\n%s\n' "$asked" "$told" | sort | head -1)" != "$asked" ]; }; then
        case "$tail" in
          *'?'*|*'？'*|下一步*|Next:*|'**'下一步*|'**'Next*) why='You leave something with the user that is not on their Roost list. Run `roost need` for it (`--pick` with the answers they would give)' ;;
          *) [ -f "$log" ] && [ -n "$from" ] && tail -c "+$((from + 1))" "$log" | grep -qE '"name" *: *"(Edit|Write|NotebookEdit)"' && why='You changed files and Roost has no result. Run `roost ok` with it, or `roost need` if something is left with the user' ;;
        esac
      fi
    fi
    put "said$tab$now$tab$bg$tab$tail"
    [ -n "$why" ] && printf '{"decision":"block","reason":"%s. Then end with one short line in the user'"'"'s language that says where things stand: no word about Roost or the list, and do not repeat your answer."}\n' "$why"
    ;;
esac
exit 0
