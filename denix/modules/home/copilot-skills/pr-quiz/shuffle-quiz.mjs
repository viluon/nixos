#!/usr/bin/env node
import { randomInt } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const MAX_CORRECT_TO_DISTRACTOR_LENGTH_RATIO = 1.2;

const [questionsPath, keyPath] = process.argv.slice(2);
if (!questionsPath || !keyPath) {
  console.error("usage: shuffle-quiz.mjs <questions.json> <key.md> > <schema.json>");
  process.exit(2);
}

const questions = JSON.parse(readFileSync(questionsPath, "utf8"));
const properties = {};
const keyLines = ["# Quiz key", ""];

questions.forEach((question, index) => {
  const number = index + 1;
  const multiSelect = Array.isArray(question.correct);
  const correct = multiSelect ? question.correct : [question.correct];
  requireDistractors(number, question.distractors);
  const options = shuffle([...correct, ...question.distractors]);
  requireUnique(number, options);
  warnIfCorrectStandsOut(number, correct, question.distractors);

  const choices = options.map((title, position) => ({ const: letter(position), title: `${letter(position)}) ${title}` }));
  const answer = correct.map((text) => letter(options.indexOf(text))).sort();
  const id = `q${String(number).padStart(2, "0")}_${question.id}`;
  const title = `${number}. ${question.title}`;
  properties[id] = {
    ...(multiSelect
      ? { type: "array", title: `${title} (select all that apply)`, items: { anyOf: choices } }
      : { type: "string", title, oneOf: choices }),
    ...(question.description ? { description: question.description } : {}),
  };
  keyLines.push(`${number}. ${id}: ${answer.join(", ")} — ${question.explanation}`);
});

writeFileSync(keyPath, `${keyLines.join("\n")}\n`);
console.log(JSON.stringify({ properties, required: [] }, null, 2));

function shuffle(items) {
  for (let i = items.length - 1; i > 0; i--) {
    const j = randomInt(i + 1);
    [items[i], items[j]] = [items[j], items[i]];
  }
  return items;
}

function letter(position) {
  return String.fromCharCode("a".charCodeAt(0) + position);
}

function requireDistractors(number, distractors) {
  if (!Array.isArray(distractors) || distractors.length === 0) {
    console.error(`question ${number}: distractors must be a non-empty list`);
    process.exit(1);
  }
}

function requireUnique(number, options) {
  if (new Set(options).size !== options.length) {
    console.error(`question ${number}: options must be unique`);
    process.exit(1);
  }
}

function warnIfCorrectStandsOut(number, correct, distractors) {
  const longestDistractor = Math.max(...distractors.map((text) => text.length));
  if (correct.some((text) => text.length > longestDistractor * MAX_CORRECT_TO_DISTRACTOR_LENGTH_RATIO)) {
    console.error(`question ${number}: a correct option is much longer than all distractors, balance the lengths`);
  }
}
