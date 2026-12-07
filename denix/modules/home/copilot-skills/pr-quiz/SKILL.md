---
name: pr-quiz
description: >
  In-depth multiple-choice quiz on user's understanding of PR or code change.
  Use when user asks for quiz on PR, branch or change.
---

## 1. Collect facts

1. Change unspecified: current branch's PR. Read whole diff and code it calls or generates
2. Topics:
   - Corner cases: empty input, single item, name clashes, renames or breakage elsewhere
   - Tricky parts: subtle language semantics, unsafe APIs, framework lifecycles
   - Build-time cost: new modules, prerequisite tasks, critical path, generated code
   - Run-time cost: allocations, copies, per-call overhead, hot paths
   - Why code exists: each flag, guard, helper, test fixture, test setup
   - Failure diagnosis: finding failed step from logs, metrics, traces
3. Verify each answer with evidence, not memory: dependency source, small compiled probe, build tool's task graph, running code or tests.
   Unverifiable answer: drop question

## 2. Write questions

1. 10-12 questions in topic order, as concrete scenarios, not definitions
2. Guessing must not pass:
   - Options of a question: similar length and detail; real identifiers and mechanisms in distractors too
   - Distractors from real misconceptions: true for different code, half true, pre-change behavior, obvious answer when wrong
   - No giveaway words ("always", "never", "only"), absurd options, or "all/none of the above"
   - No question, scenario or option may reveal another question's answer
   - Some multi-select questions, some with a single correct option, so format hides correct-option count
3. Write questions to `files/quiz-questions.json` in session folder:

   ```json
   [
     {
       "id": "short-kebab-id",
       "title": "Short question?",
       "description": "Scenario with real identifiers.",
       "correct": "Correct option. Multi-select: list of correct options.",
       "distractors": ["Wrong option 1", "Wrong option 2", "Wrong option 3"],
       "explanation": "Why correct, with evidence (file:line, command output)."
     }
   ]
   ```

## 3. Shuffle options, write answer key

```sh
node ~/.copilot/skills/pr-quiz/shuffle-quiz.mjs \
  <session>/files/quiz-questions.json <session>/files/quiz-key.md > <session>/files/quiz-schema.json
```

Never show key to user

## 4. Ask

1. Post short message: question count, topics, freeform answers allowed, grading with explanations follows. No hints
2. In separate later response, call `ask_user` with no other output (it hides same-response text):
   `message` one short line, `requestedSchema` contents of `quiz-schema.json`

## 5. Grade

1. Read `quiz-key.md`, compare each answer with it. Grade freeform answers on content
2. Table: question, user's answer, correct answer, result
3. Each wrong or partly correct answer: brief explanation with evidence (file:line, command output)
4. User disputes premise (for example "this code must not exist"): examine claim. User right: say so, offer change
5. Give score
