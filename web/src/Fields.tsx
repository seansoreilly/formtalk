import { ArrowRightIcon, CheckIcon, CircleAlertIcon } from "lucide-react";
import { type FormEvent, type ReactElement, useState } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { type Field, type Form, isNeeded } from "./api";

const STATUS: Record<Field["status"], string> = {
  empty: "Not answered",
  answered: "Answered",
  invalid: "Needs another go",
  skipped: "Skipped",
  confirmed: "Checked",
};

const ROW: Record<Field["status"], string> = {
  empty: "",
  answered: "bg-answered",
  invalid: "bg-attention",
  skipped: "",
  confirmed: "bg-answered",
};

interface Props {
  form: Form;
  current: string | null;
  onSave: ((field: string, value: string) => Promise<Field>) | null;
}

/** Every question, grouped as on the form. Answers can be edited when `onSave` is given. */
export function Fields({ form, current, onSave }: Props): ReactElement {
  return (
    <div className="grid gap-5">
      {form.sections.map((section) => {
        const fields = form.fields.filter((f) => f.section === section.id);
        return (
          <section key={section.id}>
            <h3 className="mb-2 text-lg font-bold">{section.title}</h3>
            <ul className="grid gap-1.5">
              {fields.map((field) => (
                <li
                  key={field.id}
                  className={
                    onSave
                      ? "py-1"
                      : `rounded-lg px-3 py-1.5 ${field.id === current ? "bg-asking outline-2 outline-foreground" : ROW[field.status]}`
                  }
                  aria-current={field.id === current ? "step" : undefined}
                >
                  {onSave ? (
                    <Editor field={field} onSave={onSave} />
                  ) : (
                    <Answer field={field} current={field.id === current} />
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

function Answer({ field, current }: { field: Field; current: boolean }): ReactElement {
  const invalid = field.status === "invalid";
  const Icon = current
    ? ArrowRightIcon
    : invalid
      ? CircleAlertIcon
      : field.value
        ? CheckIcon
        : null;
  const tone = invalid && !current ? "font-bold text-destructive" : "";
  return (
    <div className="grid grid-cols-[1.5rem_minmax(0,1fr)_minmax(0,1.2fr)] gap-2">
      <span className={`flex h-[1.5em] items-center ${tone}`} aria-hidden="true">
        {Icon && <Icon className="size-5" strokeWidth={3} />}
      </span>
      <span>
        {field.label}
        {!field.required && <Optional />}
      </span>
      <span
        className={`wrap-anywhere ${tone || (field.value || current ? "font-bold" : "text-muted-foreground")}`}
      >
        {field.value ??
          (current && !invalid ? (
            "Answering now"
          ) : field.status === "empty" ? (
            // A column of "Not answered" is noise to the eye, but a screen reader needs to hear it.
            <span className="sr-only">{STATUS.empty}</span>
          ) : (
            STATUS[field.status]
          ))}
      </span>
    </div>
  );
}

function Optional(): ReactElement {
  return <small className="text-sm font-normal text-muted-foreground"> optional</small>;
}

interface EditorProps {
  field: Field;
  onSave: (field: string, value: string) => Promise<Field>;
}

function Editor({ field, onSave }: EditorProps): ReactElement {
  const [value, setValue] = useState(field.value ?? "");
  const [error, setError] = useState("");
  // The agent can change an answer while this is open. Keep anything typed but not saved.
  const [seen, setSeen] = useState(field.value);
  if (seen !== field.value) {
    setSeen(field.value);
    if (value === (seen ?? "")) setValue(field.value ?? "");
  }
  const id = `edit-${field.id}`;
  const missing = isNeeded(field);
  const options = field.options ?? (field.type === "yes_no" ? ["Yes", "No"] : null);

  const save = async (next: string): Promise<void> => {
    if (next === (field.value ?? "")) return setError("");
    try {
      const saved = await onSave(field.id, next);
      setValue(saved.value ?? "");
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "That didn't save. Try again.");
    }
  };
  // Only problems and missing answers are worth a line. An unanswered question isn't a mistake yet.
  const blank = field.required && field.status === "skipped";
  const note =
    error || (missing ? "Needed" : blank ? "Left blank, though the form asks for it" : "");
  const shared = {
    id,
    value,
    "aria-invalid": Boolean(error),
    "aria-required": field.required,
    "aria-describedby": `${id}-note`,
  };

  return (
    <form
      className="grid items-center gap-x-3 gap-y-1 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        void save(value);
      }}
    >
      <Label htmlFor={id} className="inline">
        {field.label}
        {!field.required && <Optional />}
      </Label>
      {options ? (
        <NativeSelect
          className="w-full"
          {...shared}
          onChange={(e) => {
            setValue(e.target.value);
            void save(e.target.value);
          }}
        >
          <NativeSelectOption value="">Choose one</NativeSelectOption>
          {options.map((option) => (
            <NativeSelectOption key={option}>{option}</NativeSelectOption>
          ))}
        </NativeSelect>
      ) : (
        <Input
          {...shared}
          autoComplete="off"
          onChange={(e) => setValue(e.target.value)}
          onBlur={() => void save(value)}
        />
      )}
      <span
        id={`${id}-note`}
        className={`text-sm empty:hidden sm:col-start-2 ${error ? "font-bold text-destructive" : "text-muted-foreground"}`}
        role="status"
      >
        {note}
      </span>
    </form>
  );
}
