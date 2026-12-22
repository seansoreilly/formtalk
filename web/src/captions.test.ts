import { expect, test } from "vitest";
import { addCaption, endTurn, type Line } from "./captions";

test("joins fragments and starts a new line when the speaker or turn changes", () => {
  let lines: Line[] = [];
  lines = addCaption(lines, "agent", " What is");
  lines = addCaption(lines, "agent", " your name?");
  lines = addCaption(lines, "user", "Jane");
  lines = endTurn(lines);
  lines = addCaption(lines, "user", "Citizen");
  expect(lines.map((l) => [l.who, l.text, l.done])).toEqual([
    ["agent", "What is your name?", true],
    ["user", "Jane", true],
    ["user", "Citizen", false],
  ]);
  expect(new Set(lines.map((l) => l.id)).size).toBe(3);
});

test("keeps sentences apart when a fragment starts right after one ends", () => {
  let lines: Line[] = [];
  lines = addCaption(lines, "agent", "I'll save that now.");
  lines = addCaption(lines, "agent", "What is your date of birth?");
  lines = addCaption(lines, "agent", "Or 3.5");
  expect(lines[0]?.text).toBe("I'll save that now. What is your date of birth? Or 3.5");
});
