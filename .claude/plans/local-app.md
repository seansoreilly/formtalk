# FormTalk: local app build plan

Scope: M1 to M6 running locally. Terraform and CI are written; nothing is deployed.

## Decisions
- Voice: `gemini-live-1` through the Rust proxy, model ID in config. Tools are declared BLOCKING so the agent waits for validation.
- Tests and CI use a mock Live server. The free tier allows only 20 live requests a day.
- Fillable PDFs show their fields immediately from lopdf; Document Intelligence enriches them afterwards.
- Document Intelligence page and size limits are config. The UI says when pages were not read.
- Terraform for infrastructure, region as a variable. React and TypeScript for the web app.
- Access code rather than Turnstile.

## Order
1. Skeleton, CI, Terraform (fmt and validate only)
2. Validators, tests first
3. Samples, parsing, schema merge
4. Live client, tools, mock server
5. Guidance lookup
6. Review, fill, download
7. Browser run-through, README

## Unproven until keys exist
- Live wire details: `clientContent`, `speechConfig` nesting, output mime type
- Structured output field name on `generateContent`
- Document Intelligence polygons and units on real PDFs, and availability in Australia East
- Rendering in Acrobat
