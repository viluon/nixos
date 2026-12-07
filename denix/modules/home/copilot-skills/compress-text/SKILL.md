---
name: compress-text
description: >
  Rewrite prose (skills, prompts, instructions, docs) into fewer tokens without losing meaning or clarity.
  Use when user asks to compress text or cut token count.
---

## 1. Rewrite

Test each line: would reader act wrongly without it? No: drop it. Typical drops:
- what reader learns anyway: tool output and warnings, templates and examples shown elsewhere, commands' obvious purpose, general knowledge
- details that change no action (for example how a script randomises)
- repetition: each rule once; no intro restating description, no final check restating earlier steps
- articles, filler, politeness, hedging; prepositions and connectives where meaning stays clear

Prefer:
- `condition: action` over "if X, then Y"
- fragments over full sentences, without trailing full stops
- one step per action, not one per sentence
- plain ASCII words over symbols and abbreviations. These look shorter but save no tokens and hurt readability.
  In `o200k_base`: `→`, `->` and `to` are 1 token each; `–` costs same as `-`; `e.g.` costs 1 more than `for example`
- front-matter `description` minimal: it loads in every session

Keep verbatim: code blocks, commands, identifiers, paths, URLs, numbers, quoted strings, front-matter `name`

## 2. Verify meaning

List removed phrases: `git diff --no-ext-diff --word-diff=plain <file>`
Each must survive in new text or fail the line test. Restore anything lost, especially gates ("post nothing before approval")
and steps with non-obvious purpose (for example re-reading persisted state after compaction)

## 3. Measure

```sh
nix shell nixpkgs#python313 nixpkgs#uv -c uv run -q --python python3.13 \
  ~/.copilot/skills/compress-text/count-tokens.py <(git show HEAD:<file>) <file>
```

Report tokens before, after, saved, per file
