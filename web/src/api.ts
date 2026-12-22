export type Status = "empty" | "answered" | "invalid" | "skipped" | "confirmed";
export type Box = [number, number, number, number];

export interface Field {
  id: string;
  label: string;
  question: string;
  section: string;
  type: string;
  required: boolean;
  options: string[] | null;
  page: number;
  bbox: Box;
  boxes?: { option: string; bbox: Box }[];
  value: string | null;
  status: Status;
}

export interface Form {
  form_id: string;
  title: string;
  sections: { id: string; title: string }[];
  fields: Field[];
}

export interface FormView {
  form: Form;
  reading: boolean;
  notices: string[];
}

export interface Settings {
  practice: boolean;
  /** Uploaded forms go to Document Intelligence. */
  documents: boolean;
  /** Google keeps calls for up to 24 hours, so a dropped one can carry on. */
  keeps_calls: boolean;
  access_code: boolean;
  max_mb: number;
  max_pages: number;
}

/** Required and not answered yet. Left blank on purpose doesn't count. */
export const isNeeded = (f: Field): boolean => f.required && !f.value && f.status !== "skipped";

/** The form has expired or been deleted. */
export class Gone extends Error {}

async function request(url: string, options?: RequestInit): Promise<Response> {
  try {
    return await fetch(url, options);
  } catch {
    throw new Error("I can't reach FormTalk. Check your connection and try again.");
  }
}

async function check(response: Response): Promise<Response> {
  if (response.ok) return response;
  const body: unknown = await response.json().catch(() => null);
  const message =
    typeof body === "object" && body !== null && "error" in body ? String(body.error) : null;
  const text = message ?? "The server didn't answer properly. Try again.";
  throw response.status === 404 ? new Gone(text) : new Error(text);
}

async function json<T>(response: Response): Promise<T> {
  return (await check(response)).json() as Promise<T>;
}

export const path = (id: string): string => `/api/forms/${id}`;

export async function settings(): Promise<Settings> {
  return json(await request("/api/config"));
}

// Headers can only carry plain letters, and access codes only use them.
const plain = (code: string): string => code.trim().replace(/[^ -~]/g, "?");

export async function upload(file: Blob, code: string): Promise<FormView> {
  const body = new FormData();
  body.append("file", file, "form.pdf");
  return json(
    await request("/api/forms", {
      method: "POST",
      headers: { "x-access-code": plain(code) },
      body,
    }),
  );
}

export async function sample(name: string): Promise<Blob> {
  return (await check(await request(`/samples/${name}`))).blob();
}

export async function view(id: string): Promise<FormView> {
  return json(await request(path(id)));
}

export async function save(id: string, field: string, value: string): Promise<Field> {
  const response = await request(`${path(id)}/fields/${encodeURIComponent(field)}`, {
    method: "PATCH",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ value }),
  });
  return (await json<{ field: Field }>(response)).field;
}

export async function filled(id: string): Promise<{ pdf: Blob; unsupported: string[] }> {
  const response = await check(await request(`${path(id)}/filled`));
  const ids = response.headers.get("x-unsupported-fields") ?? "";
  return { pdf: await response.blob(), unsupported: ids.split(",").filter(Boolean) };
}

export async function forget(id: string): Promise<void> {
  // If this fails, the server deletes the form by itself after 30 minutes unused.
  await fetch(path(id), { method: "DELETE", keepalive: true }).catch(() => undefined);
}
