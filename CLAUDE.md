@AGENTS.md

## Notes for Claude Code

- The agent-hub plugin runs the routine above: `/agent-hub:start` at the start of a session, `/agent-hub:finish` before you report, `/agent-hub:rule` when the owner corrects you or sets a rule.
- Its hooks show the must-follow rules and open claims when a session starts, show the path notes from `ai/NOTES.md` before you edit a matching file, and take and release the build locks listed in `ai/hub.json`.
- Your auto-memory is private to this folder's sessions. Use it for how to work with the owner; put project knowledge in `ai/`.
