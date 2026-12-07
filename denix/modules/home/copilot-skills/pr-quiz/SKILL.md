---
name: pr-quiz
description: >
  Make an in-depth multiple-choice quiz with ask_user that tests how well the user understands a PR or a code change:
  corner cases, tricky parts, build-time and run-time overhead, and why each part of the code exists.
  Grade the answers with evidence.
  Use when the user asks for a quiz about a PR, a branch or a change, or types /pr-quiz.
---

Make a quiz that only a person who understands the change can pass.
Each answer must have evidence. A guess must not be sufficient to pass.

## 1. Collect the facts

1. Find the change. If the user did not specify it, use the PR of the current branch:
   - `gh pr view --json number,title,url,baseRefName`
   - `git log --oneline <base>..HEAD` and `git diff <base>...HEAD --stat`
2. Read all of the diff.
   Also read the code that the change calls or generates: library sources, generated code, build files and tests.
3. Find the topics:
   - **Corner cases:** empty input, one item, name clashes, changes that rename or break other code.
   - **Tricky parts:** language rules (inline and crossinline lambdas, contracts, value class boxing), unsafe APIs,
     the lifecycle of frameworks (for example, KSP rounds).
   - **Build-time cost:** new modules, the tasks that must complete first, the critical path, generated code.
   - **Run-time cost:** allocations, copies, boxing, telemetry for each call, hot paths.
   - **Why the code exists:** each flag, guard, helper, test fixture and test setup.
   - **Failure diagnosis:** how to find which step failed from logs, metrics or traces.
4. Make sure that each answer is correct before you use it. Use evidence, not memory:
   - Read the library source (for example, the sources JAR in the Coursier cache).
   - Compile a small probe and read the bytecode with `javap -p`.
   - Show the task graph with the build tool (for example, `./mill plan <task>`).
   - Run the code or the tests.
5. If you cannot verify an answer, do not use that question.

## 2. Write the questions

1. Write 10 to 12 questions. Put them in the order of the topics.
2. Use concrete scenarios with real identifiers, not definitions.
   Put the scenario in `description`. Keep `title` short.
3. Make the quiz hard to guess:
   - Do not put the options in an order yourself. The script in step 3 shuffles the options of each question.
   - Give all options of a question approximately the same length and the same level of detail.
     The longest and most specific option must not always be the correct one.
     Use real identifiers and real mechanisms in the distractors too.
   - Write distractors from real misconceptions:
     - a statement that is true for different code,
     - a statement that is half true,
     - the behavior before the change,
     - the obvious answer, when it is wrong.
   - Include traps where the intuitive answer is wrong.
     For example, a nullable value class that wraps a non-null reference type is not boxed.
   - Do not use words that show that an option is wrong, for example "always", "never" or "only".
     Do not use options that are clearly absurd.
   - Make sure that no question, scenario or option gives the answer to a different question.
   - Use multi-select for some questions. In some of them, make only one option correct.
     Then the format does not show how many options are correct.
   - Do not use "all of the above" or "none of the above".
4. Write the questions to `files/quiz-questions.json` in the session folder:

   ```json
   [
     {
       "id": "short-kebab-id",
       "title": "Short question?",
       "description": "Scenario with real identifiers.",
       "correct": "The correct option. For multi-select, use a list of the correct options.",
       "distractors": ["Wrong option 1", "Wrong option 2", "Wrong option 3"],
       "explanation": "Why the correct option is correct, with evidence (file:line, command output)."
     }
   ]
   ```

## 3. Shuffle the options and write the answer key

1. Run this command:

   ```sh
   node ~/.copilot/skills/pr-quiz/shuffle-quiz.mjs \
     <session>/files/quiz-questions.json <session>/files/quiz-key.md > <session>/files/quiz-schema.json
   ```

   The script shuffles the options of each question with a cryptographic random source.
   It writes the answer key and prints the `requestedSchema` for `ask_user`.
2. If the script warns that a correct option is much longer than the distractors, change the options.
   Then run the script again.
3. Do not show the answer key to the user.
   The key stays in the session folder, so grading is possible after the context is compacted.

## 4. Ask the questions

1. Post a short message that tells:
   - the number of questions,
   - the topics,
   - that the user can type a freeform answer,
   - that you will grade the answers and explain them.

   Do not give hints.
2. In a different, later response, call `ask_user` with no other output.
   `ask_user` hides text that is in the same response.
   - `message`: one short line.
   - `requestedSchema`: the contents of `quiz-schema.json`.

## 5. Grade the answers

1. Read the answer key. Compare each answer with it.
2. Show a table with these columns: question, answer of the user, correct answer, result.
3. For each wrong or partly correct answer, explain the correct answer with evidence (file:line, command output).
   Keep the explanation short.
4. Grade freeform answers on their content.
5. If the user disagrees with the premise of a question (for example, "this code must not exist"), examine the claim.
   If the user is correct, say so and offer the change.
6. Give the score.
