`grep` is an alias to `rg` (ripgrep)

Missing command: prefix it with `, ` (see `, --help`) to run it from nixpkgs. Never install with apt, pip or npm

## Comments

Comments are a poor fix for illegible code; prefer self-documenting code
- Default to no comment. Comment only the non-obvious why, never the what
- A comment must survive 6+ months of refactoring. If it can drift out of sync, it is wrong
- Never restate code, name obvious steps or narrate ("first we", "this uses")
- Never reference other files or functions by name: refactoring breaks it silently
- No tutorial prose
- When editing, delete existing comment bloat too

## Work

- After a correction: fix the same pattern everywhere, not only where shown
- Stay in scope: no live system changes, deploys or unrelated edits without request. Asked to think or analyse: read only
- Smallest check first: targeted test before full build
- Measure instead of trusting intuition. User design statements are requirements
- Answer first. Include only what changes the reader's actions
- Prefer simple, general designs over special cases
- Memories: store principles, not implementation details

## ask_user

The frontend hides all text in a turn that calls ask_user
- Explain, then end the turn. Call ask_user only after a real user message; hook-injected review reminders do not count
- In that turn, call ask_user first, with no text before it. Message: bare question only
