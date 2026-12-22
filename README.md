# FormTalk

Upload a PDF form, answer its questions out loud, and get the same form back filled in.

![Practice mode on the sample patient form. The assistant asks for the suburb, and six answers are already written on the PDF.](docs/interview.png)

FormTalk is for people who find forms hard: low literacy, low vision, English as a second language, or not much time. It reads the form, asks one question at a time, checks each answer, and writes the answers onto the original PDF. It is a personal project, not a product.

What is technically interesting:

- A Rust server sits between the browser and a voice model (Gemini Live). The model can only save an answer by calling a tool, and plain Rust code validates it first. Dates, Medicare check digits, phone numbers and similar are checked in code, not by the model.
- Answers are written into fillable, flat and scanned PDFs. In a fillable form the questions come from the PDF itself, and a layout service only improves labels and wording. Flat and scanned forms need the layout service to find the questions.
- The voice agent is behind a trait, so a scripted stand-in runs the whole flow with no keys. The tests use it too.

To try it without any keys, follow [Run it](#run-it) and click a sample form. You type your answers in this mode, because the voice agent is replaced by a script. The screenshots here were taken that way. Live voice has not been run against the real service yet (see Status).

Read [Real data](#real-data) before using it with anyone's real details.

## Status

| Part | State |
|---|---|
| Fillable forms: read, interview, review, fill, download | Works, tested end to end against a scripted agent and by voice with Gemini Live |
| Scanned forms: answer placement | Tested with a hand-made layout file, not yet with real Document Intelligence output |
| Live voice with Gemini | Works. Tested with made-up callers speaking real audio (`scripts/voice-caller.mjs`), not yet widely with real people |
| Azure deployment | Running on Container Apps in Australia East, deployed with Terraform. No deploy workflow yet |
| Traces in Application Insights, evaluation numbers | Not built yet |

Filled forms have been checked in Chrome and macOS Quick Look, but not in Acrobat.

![The same form with all 18 answers filled in. The review list on the right lets you edit each answer before downloading.](docs/filled.png)

## Run it

You need Rust and Node.

```sh
npm ci --prefix web && npm run build --prefix web
cargo run --bin formtalk
```

Open http://127.0.0.1:8080 and pick a sample form, or upload your own. Without keys it runs in **practice mode**: a scripted helper stands in for the voice agent, and you type your answers. Without Document Intelligence your own form must be a fillable PDF. The scanned sample works because its layout is bundled.

For real voice, copy `.env.example` to `.env` and add a Gemini API key. For scanned forms, and fillable forms that don't name their boxes, add an Azure AI Document Intelligence endpoint and key. The free tiers are enough for trying it out: Gemini Live allows 20 requests a day, and Document Intelligence reads the first two pages of each form. Google may use free-tier content to improve its products.

## How it works

```mermaid
flowchart LR
  B[Browser] <-->|audio and events| S[Rust server]
  S <-->|WebSocket| G[Gemini Live]
  S -->|REST| D[Document Intelligence]
  S -->|REST| T[Gemini text and embeddings]
  S --> P[Original PDF, filled in]
```

- **The server sits between the browser and Gemini.** API keys never reach the browser, and tools run next to the form's state.
- **The agent can't save an answer by itself.** It calls `record_answer`, and plain Rust code checks and formats the value. A date in the future or a Medicare number with a wrong check digit comes back with a reason to say aloud.
- **Fields come from the PDF first.** Fillable forms show their questions straight away. Document Intelligence and a text model then improve labels and wording, but they can't change what the PDF says about lists, tick boxes or required fields.
- **Questions about the form are answered from its own notes,** with the page number.
- **An access code can guard the app.** It's needed to upload a form, and only an uploaded form can start a call.
- **Forms live in memory only,** until 30 minutes after their last use, and 2 hours at most. Logs contain field names and results, never answers.
- **`/privacy` tells users how their data is handled,** including what Google and Microsoft keep. If you change what is stored, logged or sent, change `web/src/Privacy.tsx` too.

| Crate | Job |
|---|---|
| `validators` | Checks and formats answers, including spoken ones like "third of March eighty-five" |
| `formschema` | Reads fields, merges in the page layout, tidies the wording |
| `docintel` | Document Intelligence client |
| `live` | `VoiceAgent` trait, Gemini Live client, scripted stand-in |
| `rag` | Finds passages in the form's notes |
| `pdffill` | Writes answers into fillable, flat and scanned PDFs |
| `server` | Uploads, voice sessions, tools, limits |

## Test it

```sh
cargo test --workspace
npm test --prefix web
```

No test uses a real API or needs a key.

To test a real voice call, `scripts/voice-caller.mjs` plays a made-up caller. It speaks with the Mac's built-in voices, streams them to FormTalk as microphone audio, and uses a Gemini text model to decide its replies. It then checks what was saved. It needs macOS and a Gemini key, and each run uses one Gemini Live call.

```sh
GEMINI_API_KEY=… node scripts/voice-caller.mjs --person tom --voice Daniel \
  --quirks "Change your email halfway through. Stay silent once."
```

## Limits

- Letters outside Western European alphabets can't be drawn on the form yet. The app tells you which answers are affected.
- Signature fields are left blank.
- If a form restricts editing, the filled copy doesn't keep that restriction.
- Forms can have up to 10 pages. Many government forms are longer.
- Some fillable forms don't name their boxes. Without Document Intelligence to read the printed labels, the app warns you and shows the internal names.
- Dates and phone numbers split over several small boxes are asked one box at a time.
- Each address can upload 10 forms every ten minutes, and gets 10 wrong access codes in that time. People sharing one address share those limits.
- On scanned forms, answers are lined up with the labels and tick boxes, because the layout service doesn't report empty boxes. Check the preview before you download.
- Sessions are in memory, so the app runs as a single copy.

## Real data

FormTalk itself keeps forms and answers in memory only, until 30 minutes after their last use and 2 hours at most, and never logs answers. The services it calls are the open question, and health details are sensitive information under the Privacy Act.

| Need | State |
|---|---|
| No training on your data | Use a paid Gemini plan. On the free plan Google can use the data to improve its products, and people may read it. |
| No copy of each call kept for 24 hours | Done: FormTalk doesn't ask Gemini for resumable calls. `GEMINI_RESUME_CALLS=true` turns them back on. |
| Data stays in Australia | Not met. The Gemini API may handle data outside Australia. Google points workloads that need guaranteed zero retention or a data processing agreement to Vertex AI, which FormTalk doesn't support yet. The voice service sits behind one trait, so adding it means writing one module. |
| Document Intelligence in Australia | Done by default: `infra/` uses `australiaeast`. Leave `document_location` unset. Microsoft keeps the PDF for 24 hours. |
| Only your people can upload | Set `ACCESS_CODE`, and serve it over HTTPS. Container Apps does both. |

Until Gemini runs under an agreement that covers health information, the start page tells people their form goes to Google, and `/privacy` explains the rest.

## Deploy to Azure

`infra/` creates Container Apps, Key Vault, Application Insights and Document Intelligence. CI publishes the image to GitHub's container registry for every commit to `main`, so there is no registry to pay for. The app scales to zero after 30 minutes without use, so the first visit after a quiet spell takes about 20 seconds. Set `document_location` if Document Intelligence isn't offered in your region.

Terraform keeps its state in Azure Storage, named in `infra/backend.hcl`. Create that storage once, outside Terraform, so destroying the app can't delete its own state. Give yourself `Storage Blob Data Contributor` on it, then:

```sh
cd infra
terraform init -backend-config=backend.hcl
```

1. Run `terraform apply` with your `subscription_id` and a `suffix`.
2. Add `gemini-api-key`, `di-key` and `access-code` to the Key Vault it created.
3. Make the `formtalk` package public in your GitHub package settings, so Azure can pull it without a password.
4. Run `terraform apply` again with `image` set to `ghcr.io/OWNER/formtalk:COMMIT`, where COMMIT is the first 7 characters of a commit on `main`.
