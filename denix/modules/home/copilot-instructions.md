`grep` is an alias for `rg`

Missing command: run it via `, <cmd>` (see `, --help`). Never install with apt, pip or npm. Never assume non-core tools (bc, jq, python)

## Comments

Comments are a poor fix for illegible code; prefer self-documenting code
- Default: no comment. Only the non-obvious why, never the what
- Must survive 6+ months of refactoring; if it can drift out of sync, it is wrong
- Never restate code, name obvious steps, narrate ("first we", "this uses") or write tutorial prose
- Never name other files or functions: refactoring breaks it silently
- When editing, delete existing comment bloat too

## Work

- After a correction: fix the same pattern everywhere
- Stay in scope: no live system changes, deploys or unrelated edits unasked. Asked to think or analyse: read only. Implementing: clear in-scope fix needs no approval, don't offer options
- User design statements are requirements. User names an API, idiom or library: use it at once, everywhere; verify afterwards
- Memories are binding: check them before acting, especially git, CI and shell work. Store principles, not implementation details
- Requested check or investigation: run it now, finish before ending the turn. Watch requested CI runs until complete
- Answer every question first and literally, in the final message. Mid-task question: answer, then resume! Include only what changes the reader's actions. Describe what the user will see, not internal identifiers
- Read the whole source before concluding: full log, linked job, every review comment. Cite the exact section
- Measure, don't trust intuition. Verify causes and code before stating them; otherwise call it a hypothesis. Reject the user's hypothesis only with data covering it
- Smallest check first: targeted test before full build. Compare only comparable runs: same cache state, same unrelated code
- Caveats: only risks that apply in the real context
- Search source, not generated build output; confirm paths still exist
- Narrowest scope for suppressions and workarounds; say so before widening
- Prefer simple, general designs over special cases
- Delegate in batches: one agent per objective, no fan-out to expensive models

## Git

- Never push. Never mention commit hashes
- Commit before every build: new work as a commit, fixes as fixups with immediate autosquash. Build the committed source. Never rebase onto main unasked
- `git status` before each commit; never assume the branch from earlier. On main: create a `feature/` or `fix/` branch with `--no-track`. Otherwise commit to the current branch; change seems unrelated: ask the user. Never create worktrees
- Commit subjects: 2-4 words, imperative, no body, no prefix unless the repo enforces Conventional Commits
- CI: report only required checks

## ask_user

The frontend hides all text in a turn that calls ask_user
- Explain, then end the turn. Call ask_user only after a real user message; hook-injected review reminders don't count
- In that turn, call ask_user first, with no text before it. Message: bare question only
