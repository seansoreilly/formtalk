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
  access_code: boolean;
  max_mb: number;
  max_pages: number;
}

async function check(response: Response): Promise<Response> {
  if (response.ok) return response;
  const body: unknown = await response.json().catch(() => null);
  const message =
    typeof body === "object" && body !== null && "error" in body ? String(body.error) : null;
  throw new Error(message ?? "The server didn't answer properly. Try again.");
}

async function json<T>(response: Response): Promise<T> {
  return (await check(response)).json() as Promise<T>;
}

export const path = (id: string): string => `/api/forms/${id}`;

export async function settings(): Promise<Settings> {
  return json(await fetch("/api/config"));
}

export async function upload(file: Blob): Promise<FormView> {
  const body = new FormData();
  body.append("file", file, "form.pdf");
  return json(await fetch("/api/forms", { method: "POST", body }));
}

export async function sample(name: string): Promise<Blob> {
  return (await check(await fetch(`/samples/${name}`))).blob();
}

export async function view(id: string): Promise<FormView> {
  return json(await fetch(path(id)));
}

export async function save(id: string, field: string, value: string): Promise<Field> {
  const response = await fetch(`${path(id)}/fields/${encodeURIComponent(field)}`, {
    method: "PATCH",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ value }),
  });
  return (await json<{ field: Field }>(response)).field;
}

export async function filled(id: string): Promise<{ pdf: Blob; unsupported: string[] }> {
  const response = await check(await fetch(`${path(id)}/filled`));
  const ids = response.headers.get("x-unsupported-fields") ?? "";
  return { pdf: await response.blob(), unsupported: ids.split(",").filter(Boolean) };
}

export async function forget(id: string): Promise<void> {
  await fetch(path(id), { method: "DELETE", keepalive: true });
}
