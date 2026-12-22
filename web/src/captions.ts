export interface Line {
  id: number;
  who: "user" | "agent";
  text: string;
  done: boolean;
}

/** Captions arrive in fragments. Joins each one to the current line of the same speaker. */
export function addCaption(lines: Line[], who: Line["who"], text: string): Line[] {
  const last = lines.at(-1);
  if (last && last.who === who && !last.done) {
    // After a pause, such as saving an answer, the next sentence can arrive without its space.
    const gap = /[.?!]$/.test(last.text) && /^[A-Z]/.test(text) ? " " : "";
    return [...lines.slice(0, -1), { ...last, text: last.text + gap + text }];
  }
  const closed = lines.map((line) => (line.done ? line : { ...line, done: true }));
  return [...closed, { id: (last?.id ?? 0) + 1, who, text: text.trimStart(), done: false }];
}

export function endTurn(lines: Line[]): Line[] {
  return lines.map((line) => (line.done ? line : { ...line, done: true }));
}
