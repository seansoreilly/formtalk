import { type FormEvent, type ReactElement, useState } from "react";
import type { Field, Form } from "./api";

const STATUS: Record<Field["status"], string> = {
  empty: "Not answered",
  answered: "Answered",
  invalid: "Needs another go",
  skipped: "Skipped",
  confirmed: "Checked",
};

interface Props {
  form: Form;
  current: string | null;
  onSave: ((field: string, value: string) => Promise<void>) | null;
}

/** Every question, grouped as on the form. Answers can be edited when `onSave` is given. */
export function Fields({ form, current, onSave }: Props): ReactElement {
  return (
    <div className="fields">
      {form.sections.map((section) => {
        const fields = form.fields.filter((f) => f.section === section.id);
        return (
          <section key={section.id}>
            <h3>{section.title}</h3>
            <ul>
              {fields.map((field) => (
                <li
                  key={field.id}
                  className={`field field-${field.status}`}
                  aria-current={field.id === current ? "step" : undefined}
                >
                  {onSave ? (
                    <Editor key={`${field.id}-${field.value}`} field={field} onSave={onSave} />
                  ) : (
                    <Answer field={field} />
                  )}
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}

function Answer({ field }: { field: Field }): ReactElement {
  return (
    <>
      <span className="tick" aria-hidden="true">
        {field.value ? "✓" : ""}
      </span>
      <span className="field-label">
        {field.label}
        {!field.required && <small> optional</small>}
      </span>
      <span className="field-value">{field.value ?? STATUS[field.status]}</span>
    </>
  );
}

interface EditorProps {
  field: Field;
  onSave: (field: string, value: string) => Promise<void>;
}

function Editor({ field, onSave }: EditorProps): ReactElement {
  const [value, setValue] = useState(field.value ?? "");
  const [error, setError] = useState("");
  const id = `edit-${field.id}`;
  const missing = field.required && !field.value;
  const options = field.options ?? (field.type === "yes_no" ? ["Yes", "No"] : null);

  const save = async (next: string): Promise<void> => {
    if (next === (field.value ?? "")) return setError("");
    try {
      await onSave(field.id, next);
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "That didn't save. Try again.");
    }
  };
  const shared = {
    id,
    value,
    "aria-invalid": Boolean(error) || missing,
    "aria-describedby": `${id}-note`,
  };

  return (
    <form
      className="editor"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        void save(value);
      }}
    >
      <label htmlFor={id}>
        {field.label}
        {!field.required && <small> optional</small>}
      </label>
      {options ? (
        <select
          {...shared}
          onChange={(e) => {
            setValue(e.target.value);
            void save(e.target.value);
          }}
        >
          <option value="">Choose one</option>
          {options.map((option) => (
            <option key={option}>{option}</option>
          ))}
        </select>
      ) : (
        <input
          {...shared}
          autoComplete="off"
          onChange={(e) => setValue(e.target.value)}
          onBlur={() => void save(value)}
        />
      )}
      <span id={`${id}-note`} className={error || missing ? "note note-bad" : "note"} role="status">
        {error ||
          (missing ? "This needs an answer before you can download." : STATUS[field.status])}
      </span>
    </form>
  );
}
