#!/usr/bin/env node
// A made-up caller that fills in the sample patient form by voice, to test FormTalk end to end.
//
// It speaks with the Mac's built-in voices (`say`), streams that audio to FormTalk as if it came
// from a microphone, listens to the assistant's replies, and asks a Gemini text model what to say
// next. At the end it compares what was saved with what it meant to say.
//
//   GEMINI_API_KEY=… node scripts/voice-caller.mjs [--url http://127.0.0.1:8080] [--code …]
//       [--person jane|tom|alex] [--voice Karen] [--quirks "…"] [--minutes 7]
//
// Needs macOS for `say`. Each run uses one Gemini Live call on the FormTalk side.

import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: opts } = parseArgs({
  options: {
    url: { type: "string", default: "http://127.0.0.1:8080" },
    code: { type: "string", default: process.env.ACCESS_CODE ?? "" },
    person: { type: "string", default: "jane" },
    voice: { type: "string", default: "Karen" },
    quirks: { type: "string", default: "" },
    minutes: { type: "string", default: "7" },
    model: { type: "string", default: "gemini-3.5-flash-lite" },
    fallback: { type: "string", default: "gemini-3.5-flash" },
  },
});

const PEOPLE = {
  jane: {
    full_name: ["Jane Citizen", "Jane Citizen"],
    date_of_birth: ["3 March 1985", "03/03/1985"],
    sex: ["Female", "Female"],
    email: ["jane@example.com", "jane@example.com"],
    mobile: ["0491 570 006", "0491 570 006"],
    street: ["1 Sample Street", "1 Sample Street"],
    suburb: ["Newtown", "Newtown"],
    state: ["New South Wales", "NSW"],
    postcode: ["2042", "2042"],
    medicare_number: ["2222 22220 1", "2222 22220 1"],
    medicare_irn: ["1", "1"],
    card_expiry: ["May 2029", "*"],
    contact_name: ["Sam Citizen", "Sam Citizen"],
    relationship: ["Brother", "Brother"],
    contact_phone: ["0491 570 156", "0491 570 156"],
    allergies: ["Penicillin", "Penicillin"],
    medicines: ["None", "*"],
    interpreter: ["No", "No"],
  },
  tom: {
    full_name: ["Tom Testperson", "Tom Testperson"],
    date_of_birth: ["17 July 1962", "17/07/1962"],
    sex: ["Male", "Male"],
    email: ["tom.test@example.com", "tom.test@example.com"],
    mobile: ["0491 570 157", "0491 570 157"],
    street: ["22 Example Road", "22 Example Road"],
    suburb: ["Carlton", "Carlton"],
    state: ["Victoria", "VIC"],
    postcode: ["3053", "3053"],
    medicare_number: ["3333 33330 1", "3333 33330 1"],
    medicare_irn: ["2", "2"],
    card_expiry: ["November 2028", "*"],
    contact_name: ["Pat Testperson", "Pat Testperson"],
    relationship: ["Wife", "Wife"],
    contact_phone: ["0491 570 158", "0491 570 158"],
    allergies: ["None", "*"],
    medicines: ["Blood pressure tablets", "Blood pressure tablets"],
    interpreter: ["No", "No"],
  },
  alex: {
    full_name: ["Alex Placeholder", "Alex Placeholder"],
    date_of_birth: ["29 February 2000", "29/02/2000"],
    sex: ["Prefer not to say", "Prefer not to say"],
    email: ["alex@example.org", "alex@example.org"],
    mobile: ["0491 570 159", "0491 570 159"],
    street: ["Unit 5, 10 Demo Avenue", "Unit 5, 10 Demo Avenue"],
    suburb: ["West End", "West End"],
    state: ["Queensland", "QLD"],
    postcode: ["4101", "4101"],
    medicare_number: ["4444 44440 1", "4444 44440 1"],
    medicare_irn: ["3", "3"],
    card_expiry: ["January 2030", "*"],
    contact_name: ["Robin Placeholder", "Robin Placeholder"],
    relationship: ["Friend", "Friend"],
    contact_phone: ["0491 570 110", "0491 570 110"],
    allergies: ["Peanuts", "Peanuts"],
    medicines: ["Asthma puffer", "Asthma puffer"],
    interpreter: ["Yes", "Yes"],
  },
};

const person = PEOPLE[opts.person];
if (!person) throw new Error(`No such person: ${opts.person}`);
const key = process.env.GEMINI_API_KEY;
if (!key) throw new Error("Set GEMINI_API_KEY. The caller's brain is a Gemini text model.");

const RATE = 16000;
const CHUNK = 640; // 40 ms of 16-bit samples
const started = Date.now();
const secs = () => ((Date.now() - started) / 1000).toFixed(1).padStart(5);
const log = (...a) => console.log(`${secs()}s`, ...a);
const scratch = mkdtempSync(join(tmpdir(), "voice-caller-"));
const sample = join(dirname(fileURLToPath(import.meta.url)), "../samples/patient-registration.pdf");

// ---------------------------------------------------------------- speaking

/** Speaks text with a Mac voice and returns 16 kHz mono 16-bit samples. */
function speak(text) {
  const file = join(scratch, "say.wav");
  execFileSync("say", ["-v", opts.voice, "-o", file, "--file-format=WAVE", `--data-format=LEI16@${RATE}`, text]);
  const wav = readFileSync(file);
  const at = wav.indexOf("data");
  return wav.subarray(at + 8, at + 8 + wav.readUInt32LE(at + 4));
}

let queue = Buffer.alloc(0);
let speakingUntil = 0;
function play(pcm) {
  queue = Buffer.concat([queue, pcm]);
  speakingUntil = Date.now() + (queue.length / 2 / RATE) * 1000;
}

// ---------------------------------------------------------------- thinking

const facts = Object.entries(person)
  .map(([field, [say]]) => `${field}: ${say}`)
  .join("\n");

async function decide(transcript, note) {
  const prompt = `You are role-playing a person filling in a patient registration form by talking to a voice assistant on the phone. Use only these made-up details:
${facts}
Behaviour: answer only what you are asked, briefly and naturally, as people talk. Say numbers the way people say them aloud. Spell your name or email letter by letter only when asked. When the assistant reads a number back, compare it digit by digit with your details, ignoring spaces and how the digits are grouped. Confirm it if every digit matches; otherwise say which part is wrong, digit by digit. If you are asked something your details don't cover, say you don't know or that it's fine to skip.
${opts.quirks ? `Extra behaviour for this test: ${opts.quirks}` : ""}
${note ?? ""}

The conversation so far:
${transcript.map((t) => `${t.who === "agent" ? "Assistant" : "You"}: ${t.text}`).join("\n")}

Reply with JSON: {"say": "what you say next", "wait": false}. To stay silent instead, as a test of whether the assistant carries on, reply {"say": "", "wait": true}.`;
  // Busy models return 503 now and then, so retry and fall back to a second model.
  let last = "";
  const models = [opts.model, opts.fallback, "gemini-flash-lite-latest"];
  for (let attempt = 0; attempt < 9; attempt++) {
    const model = models[attempt % models.length];
    if (attempt) await new Promise((r) => setTimeout(r, 700 * attempt));
    const response = await fetch(
      `https://generativelanguage.googleapis.com/v1beta/models/${model}:generateContent`,
      {
        method: "POST",
        headers: { "content-type": "application/json", "x-goog-api-key": key },
        body: JSON.stringify({
          contents: [{ role: "user", parts: [{ text: prompt }] }],
          generationConfig: { responseMimeType: "application/json", temperature: 0.7 },
        }),
      },
    );
    const body = await response.json();
    const text = body.candidates?.[0]?.content?.parts?.[0]?.text;
    if (text) return JSON.parse(text);
    last = JSON.stringify(body).slice(0, 300);
  }
  throw new Error(`The caller's brain failed: ${last}`);
}

// ---------------------------------------------------------------- the call

const http = opts.url.replace(/\/$/, "");
const upload = new FormData();
upload.append("file", new Blob([readFileSync(sample)], { type: "application/pdf" }), "form.pdf");
const made = await fetch(`${http}/api/forms`, {
  method: "POST",
  body: upload,
  headers: opts.code ? { "x-access-code": opts.code } : {},
});
const formId = (await made.json()).form?.form_id;
if (!formId) throw new Error(`Upload failed with ${made.status}`);
for (let i = 0; i < 120; i++) {
  const now = await (await fetch(`${http}/api/forms/${formId}`)).json();
  if (!now.reading) break;
  await new Promise((r) => setTimeout(r, 250));
}
log(`form ${formId} ready; ${opts.person} speaking as ${opts.voice}`);

const transcript = [];
const turns = []; // { text, asked, latencyMs }
const heard = []; // what FormTalk heard the caller say
const events = { prompted: 0, stalls: 0, interrupted: 0, review: false };
let agentText = "";
let firstSound = 0;
let lastAudio = 0;
let waitingSince = 0;
let thinking = false;
let waitedOnce = false;
let finished = false;

const ws = new WebSocket(`${http.replace(/^http/, "ws")}/api/forms/${formId}/voice`);
ws.binaryType = "arraybuffer";
const pump = setInterval(() => {
  if (ws.readyState !== WebSocket.OPEN) return;
  const take = Math.min(queue.length, CHUNK * 2);
  const out = Buffer.alloc(CHUNK * 2); // silence unless speaking
  queue.copy(out, 0, 0, take);
  queue = queue.subarray(take);
  ws.send(out);
}, (CHUNK / RATE) * 1000);

async function respond(note) {
  if (thinking || finished) return;
  thinking = true;
  try {
    let next = await decide(transcript, note);
    if (waitedOnce && (next.wait || !next.say?.trim())) {
      next = await decide(transcript, "Do not stay silent again. Answer the assistant now.");
    }
    // A test of silence happens once. After that, the caller answers.
    if ((next.wait || !next.say?.trim()) && !waitedOnce) {
      waitedOnce = true;
      log("CALLER stays quiet");
      waitingSince = Date.now();
      return;
    }
    if (!next.say?.trim()) return;
    log(`CALLER: ${next.say}`);
    transcript.push({ who: "caller", text: next.say });
    waitingSince = 0;
    play(speak(next.say));
  } finally {
    thinking = false;
  }
}

ws.onopen = () => ws.send(JSON.stringify({ type: "start" }));
ws.onmessage = ({ data }) => {
  if (typeof data !== "string") {
    if (!firstSound) firstSound = Date.now();
    lastAudio = Date.now();
    return;
  }
  const m = JSON.parse(data);
  if (m.type === "caption" && m.who === "agent") agentText += m.text;
  else if (m.type === "caption" && m.who === "user") heard.push(m.text);
  else if (m.type === "field") log(`  saved ${m.field.id} = ${JSON.stringify(m.field.value)} (${m.field.status})`);
  else if (m.type === "interrupted") events.interrupted++;
  else if (m.type === "review") events.review = true;
  else if (m.type === "error") log("ERROR", m.message);
  else if (m.type === "ended") {
    log(`call ended: ${m.reason}`);
    stop();
  } else if (m.type === "turn_complete") {
    const text = agentText.trim();
    agentText = "";
    if (!text) return;
    // Latency: from the end of the caller's speech to the assistant's first sound.
    const latencyMs =
      firstSound && speakingUntil ? Math.max(0, Math.round(firstSound - speakingUntil)) : null;
    firstSound = 0;
    const prompted = waitingSince > 0;
    if (prompted) events.prompted++;
    turns.push({ text, asked: text.includes("?"), latencyMs, prompted });
    log(`AGENT${prompted ? " (after silence)" : ""}: ${text}${latencyMs !== null ? `  [${latencyMs} ms]` : ""}`);
    transcript.push({ who: "agent", text });
    waitingSince = 0;
    if (events.review) {
      setTimeout(stop, 1500);
      return;
    }
    // The assistant sometimes follows one turn straight away with another. Answer only once it rests.
    const ended = Date.now();
    setTimeout(() => {
      // Don't answer twice: skip if the caller is still speaking its last answer.
      if (lastAudio <= ended && !agentText && Date.now() > speakingUntil) respond();
    }, 1200);
  }
};

// If nobody speaks for 20 seconds, note a stall and nudge from the caller's side.
const watch = setInterval(() => {
  const quiet = Date.now() - Math.max(lastAudio, speakingUntil, waitingSince);
  if (!finished && !thinking && quiet > 20000 && turns.length) {
    events.stalls++;
    log("STALL: 20 seconds of silence on both sides");
    lastAudio = Date.now();
    respond("The assistant has gone quiet. Say something natural to get it going again.");
  }
}, 1000);
const limit = setTimeout(() => {
  log("time limit");
  stop();
}, Number(opts.minutes) * 60000);

async function stop() {
  if (finished) return;
  finished = true;
  clearInterval(pump);
  clearInterval(watch);
  clearTimeout(limit);
  try {
    ws.close();
  } catch {}
  const state = await (await fetch(`${http}/api/forms/${formId}`)).json();
  await fetch(`${http}/api/forms/${formId}`, { method: "DELETE" });
  rmSync(scratch, { recursive: true, force: true });

  const saved = Object.fromEntries(state.form.fields.map((f) => [f.id, f.value ?? null]));
  const norm = (v) => (v === null ? null : String(v).trim().toLowerCase());
  const rows = Object.entries(person).map(([field, [, want]]) => {
    const got = saved[field] ?? null;
    // "*" marks free text, where any wording, or a skip, is fine.
    const verdict =
      want === "*" || norm(got) === norm(want) ? "ok" : got === null ? "missing" : "WRONG";
    return { field, want, got, verdict };
  });
  const latencies = turns.map((t) => t.latencyMs).filter((v) => v !== null).sort((a, b) => a - b);
  const pct = (p) => latencies[Math.min(latencies.length - 1, Math.floor(p * latencies.length))];
  const silentTurns = turns.filter((t) => !t.asked).length;
  const report = {
    person: opts.person,
    voice: opts.voice,
    quirks: opts.quirks,
    seconds: Math.round((Date.now() - started) / 1000),
    reachedReview: events.review,
    fields: {
      ok: rows.filter((r) => r.verdict === "ok").length,
      wrong: rows.filter((r) => r.verdict === "WRONG").length,
      missing: rows.filter((r) => r.verdict === "missing").length,
    },
    turns: turns.length,
    turnsWithoutQuestion: silentTurns,
    promptedAfterSilence: events.prompted,
    stalls: events.stalls,
    latencyMs: latencies.length ? { median: pct(0.5), p90: pct(0.9) } : null,
  };
  console.log("\nField results:");
  for (const r of rows) if (r.verdict !== "ok") console.log(`  ${r.verdict.padEnd(7)} ${r.field}: wanted ${JSON.stringify(r.want)}, saved ${JSON.stringify(r.got)}`);
  console.log("\nWhat FormTalk heard the caller say:");
  console.log(`  ${heard.join(" | ").slice(0, 2000)}`);
  console.log(`\nREPORT ${JSON.stringify(report)}`);
  process.exit(0);
}
