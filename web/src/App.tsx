import { type FormEvent, type ReactElement, useCallback, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { Call } from "./call";
import { addCaption, endTurn, type Line } from "./captions";
import { Fields } from "./Fields";
import { PageView } from "./PageView";

/** Lets a reload pick up the same form. Only the form's id is kept, and only in this tab. */
const SAVED = "formtalk-form";

const CODE = "formtalk-code";

const messageOf = (e: unknown): string =>
  e instanceof Error ? e.message : "Something went wrong. Try again.";

export function App(): ReactElement {
  const [settings, setSettings] = useState<api.Settings | null>(null);
  const [view, setView] = useState<api.FormView | null>(null);
  const [code, setCode] = useState(() => sessionStorage.getItem(CODE) ?? "");
  const [contrast, setContrast] = useState(() => matchMedia("(prefers-contrast: more)").matches);

  useEffect(() => {
    api.settings().then(setSettings, () => undefined);
    const saved = sessionStorage.getItem(SAVED);
    if (!saved) return;
    api.view(saved).then(setView, (e: unknown) => {
      if (e instanceof api.Gone) sessionStorage.removeItem(SAVED);
    });
  }, []);

  const open = (next: api.FormView): void => {
    sessionStorage.setItem(CODE, code);
    sessionStorage.setItem(SAVED, next.form.form_id);
    setView(next);
  };
  useEffect(() => {
    document.documentElement.dataset.contrast = contrast ? "high" : "normal";
  }, [contrast]);

  return (
    <>
      <header>
        <strong className="brand">FormTalk</strong>
        <p>Demo only. Use made-up details.</p>
        <label className="switch">
          <input
            type="checkbox"
            checked={contrast}
            onChange={(e) => setContrast(e.target.checked)}
          />
          High contrast
        </label>
      </header>
      {view ? (
        <Workspace
          key={view.form.form_id}
          initial={view}
          settings={settings}
          code={code}
          onLeave={() => {
            sessionStorage.removeItem(SAVED);
            void api.forget(view.form.form_id);
            setView(null);
          }}
        />
      ) : (
        <Start settings={settings} code={code} onCode={setCode} onReady={open} />
      )}
    </>
  );
}

interface StartProps {
  settings: api.Settings | null;
  code: string;
  onCode: (code: string) => void;
  onReady: (view: api.FormView) => void;
}

function Start({ settings, code, onCode, onReady }: StartProps): ReactElement {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [over, setOver] = useState(false);

  const open = async (file: Promise<Blob> | Blob): Promise<void> => {
    setBusy(true);
    setError("");
    try {
      const pdf = await file;
      const limit = settings?.max_mb ?? 10;
      if (pdf.size > limit * 1024 * 1024) throw new Error(`That file is over ${limit} MB.`);
      onReady(await api.upload(pdf, code));
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  };

  return (
    <main className="start">
      <div className="start-words">
        <h1>Say it. We’ll write it on the form.</h1>
        <p>
          Give FormTalk a PDF form. It asks you each question out loud, checks your answers, and
          hands back the same form, filled in.
        </p>
        <p>Not sure what a question means? Just ask. The answer comes from the form's own notes.</p>
        {settings?.access_code && (
          <div className="type">
            <label htmlFor="code">Access code</label>
            <input
              id="code"
              value={code}
              autoComplete="off"
              onChange={(e) => onCode(e.target.value)}
            />
          </div>
        )}
        <div className="samples">
          <p>No form handy?</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void open(api.sample("patient-registration.pdf"))}
          >
            Use the sample patient form
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void open(api.sample("insurance-claim-scanned.pdf"))}
          >
            Use the sample scanned claim
          </button>
        </div>
      </div>
      <label
        className={`drop ${over ? "drop-over" : ""}`}
        onDragOver={(e) => {
          e.preventDefault();
          setOver(true);
        }}
        onDragLeave={() => setOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setOver(false);
          const file = e.dataTransfer.files[0];
          if (file) void open(file);
        }}
      >
        <span className="specimen" aria-hidden="true">
          {[
            ["Full name", "Jane Citizen"],
            ["Date of birth", "03/03/1985"],
            ["State", "NSW"],
          ].map(([label, answer]) => (
            <span key={label}>
              {label}
              <b>{answer}</b>
            </span>
          ))}
        </span>
        <span className="drop-title">{busy ? "Opening your form…" : "Choose a PDF form"}</span>
        <span>
          or drop it here. Up to {settings?.max_mb ?? 10} MB and {settings?.max_pages ?? 10} pages.
        </span>
        <input
          type="file"
          accept="application/pdf"
          disabled={busy}
          onChange={(e) => {
            const file = e.target.files?.[0];
            // Lets the same file be chosen again after an error.
            e.target.value = "";
            if (file) void open(file);
          }}
        />
      </label>
      {error && (
        <p className="notice notice-bad" role="alert">
          {error}
        </p>
      )}
    </main>
  );
}

interface WorkspaceProps {
  initial: api.FormView;
  settings: api.Settings | null;
  code: string;
  onLeave: () => void;
}

type Stage = "talk" | "review" | "done";

function Workspace({ initial, settings, code, onLeave }: WorkspaceProps): ReactElement {
  const [view, setView] = useState(initial);
  const [stage, setStage] = useState<Stage>("talk");
  const [lines, setLines] = useState<Line[]>([]);
  const [call, setCall] = useState<Call | null>(null);
  const [live, setLive] = useState(false);
  const [muted, setMuted] = useState(false);
  const [problem, setProblem] = useState("");
  const [typed, setTyped] = useState("");
  const [finished, setFinished] = useState<string | null>(null);
  const saving = useRef(false);
  const [asking, setAsking] = useState<string | null>(null);
  const [gone, setGone] = useState(false);
  const active = useRef<Call | null>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const answers = useRef<HTMLHeadingElement>(null);
  const captions = useRef<HTMLDivElement>(null);
  const typing = useRef<HTMLInputElement>(null);
  const { form, reading, notices } = view;
  const id = form.form_id;

  const failed = useCallback((e: unknown): void => {
    if (e instanceof api.Gone) setGone(true);
    else setProblem(messageOf(e));
  }, []);

  useEffect(() => {
    if (!reading) return;
    const timer = setInterval(() => {
      api.view(id).then(setView, failed);
    }, 700);
    return () => clearInterval(timer);
  }, [reading, id, failed]);

  // Buttons disappear as the screen changes, so put the keyboard somewhere useful.
  useEffect(() => title.current?.focus(), []);
  useEffect(() => {
    if (live) (settings?.practice ? typing : captions).current?.focus();
  }, [live, settings]);
  const show = (next: Stage): void => {
    setStage(next);
    requestAnimationFrame(() => answers.current?.focus());
  };

  useEffect(() => () => active.current?.end(), []);
  useEffect(() => () => void (finished && URL.revokeObjectURL(finished)), [finished]);

  const update = useCallback((field: api.Field) => {
    setView((v) => ({
      ...v,
      form: { ...v.form, fields: v.form.fields.map((f) => (f.id === field.id ? field : f)) },
    }));
  }, []);

  const start = (): void => {
    setProblem("");
    setLines([]);
    const next = new Call(id, code, {
      ready: () => {
        setLive(true);
        if (settings?.practice) return;
        next.startMicrophone().catch(() => {
          setMuted(true);
          setProblem("The microphone isn't available. You can type your answers instead.");
        });
      },
      caption: (who, text) => setLines((l) => addCaption(l, who, text)),
      turnComplete: () => setLines(endTurn),
      field: update,
      review: () => show("review"),
      asking: setAsking,
      error: setProblem,
      ended: (lost) => {
        if (lost)
          api
            .view(id)
            .then(
              () => setProblem("The connection dropped. Your answers are saved, so keep talking."),
              failed,
            );
        active.current = null;
        setCall(null);
        setLive(false);
        setMuted(false);
      },
    });
    active.current = next;
    setCall(next);
  };

  const send = (e: FormEvent): void => {
    e.preventDefault();
    if (!typed.trim()) return;
    call?.say(typed);
    setLines((l) => endTurn(addCaption(endTurn(l), "user", typed)));
    setTyped("");
    typing.current?.focus();
  };

  const save = async (field: string, value: string): Promise<api.Field> => {
    try {
      const saved = await api.save(id, field, value);
      update(saved);
      setFinished(null);
      setStage("review");
      return saved;
    } catch (e) {
      if (e instanceof api.Gone) setGone(true);
      throw e;
    }
  };

  const download = async (): Promise<void> => {
    if (saving.current) return;
    saving.current = true;
    setProblem("");
    try {
      const { pdf, unsupported } = await api.filled(id);
      const url = URL.createObjectURL(pdf);
      setFinished(url);
      setStage("done");
      const link = document.createElement("a");
      link.href = url;
      link.download = `${form.title.replace(/[^\w ]/g, "").trim() || "form"} - filled.pdf`;
      link.click();
      if (unsupported.length > 0) {
        const names = form.fields.filter((f) => unsupported.includes(f.id)).map((f) => f.label);
        setProblem(`Some letters may show as "?" on the form. Check: ${names.join(", ")}.`);
      }
    } catch (e) {
      failed(e);
    } finally {
      // Long enough to swallow a double click.
      setTimeout(() => {
        saving.current = false;
      }, 800);
    }
  };

  const open = form.fields.filter((f) => !f.value && f.status !== "skipped");
  const missing = form.fields.filter((f) => f.required && !f.value).length;
  const current = live ? (asking ?? open[0]?.id ?? null) : null;
  const answered = form.fields.filter((f) => f.value).length;
  const agent = lines.findLast((l) => l.who === "agent");
  const user = lines.findLast((l) => l.who === "user");

  return (
    <main className="workspace">
      <div className="paper">
        <PageView
          source={finished ?? `${api.path(id)}/original`}
          fields={form.fields}
          current={current}
          marks={!finished}
        />
      </div>
      <div className="desk">
        <div className="desk-head">
          <h1 ref={title} tabIndex={-1}>
            {form.title}
          </h1>
          <button type="button" className="quiet" onClick={onLeave}>
            Close and delete this form
          </button>
        </div>
        {notices.map((notice) => (
          <p key={notice} className="notice">
            {notice}
          </p>
        ))}
        {gone && (
          <div className="notice notice-bad" role="alert">
            <p>This form has been deleted from the server. Forms are kept for 30 minutes.</p>
            <button type="button" onClick={onLeave}>
              Choose a form again
            </button>
          </div>
        )}
        {problem && !gone && (
          <p className="notice notice-bad" role="alert">
            {problem}
          </p>
        )}

        {stage === "talk" && (
          <section className="talk" aria-label="Conversation">
            {call ? (
              <>
                <div className="captions" ref={captions} tabIndex={-1}>
                  <p className="caption-user">{user ? `You: ${user.text}` : ""}</p>
                  <p className="caption-agent">{agent?.text ?? "Connecting…"}</p>
                  {/* Screen readers hear whole sentences rather than fragments. */}
                  <p className="visually-hidden" aria-live="polite">
                    {agent?.done ? agent.text : ""}
                  </p>
                </div>
                <form className="type" onSubmit={send}>
                  <label htmlFor="typed">Type instead</label>
                  <input
                    id="typed"
                    ref={typing}
                    value={typed}
                    autoComplete="off"
                    onChange={(e) => setTyped(e.target.value)}
                  />
                  <button type="submit" disabled={!live}>
                    Send
                  </button>
                </form>
                <div className="buttons">
                  {!settings?.practice && (
                    <button
                      type="button"
                      aria-pressed={muted}
                      onClick={() => {
                        call.mute(!muted);
                        setMuted(!muted);
                      }}
                    >
                      Mute microphone
                    </button>
                  )}
                  <button type="button" onClick={() => call.end()}>
                    Stop talking
                  </button>
                </div>
              </>
            ) : (
              <>
                {settings?.practice && (
                  <p className="notice">
                    Practice mode: a scripted helper is standing in for the voice agent, so type
                    your answers.
                  </p>
                )}
                <button
                  type="button"
                  className="primary"
                  disabled={reading || form.fields.length === 0}
                  onClick={start}
                >
                  {reading ? "Reading your form…" : answered > 0 ? "Keep talking" : "Start talking"}
                </button>
              </>
            )}
          </section>
        )}

        <div className="progress">
          <h2 ref={answers} tabIndex={-1}>
            {stage === "talk" ? "Your answers" : "Check your answers"}
          </h2>
          <p>
            {answered} of {form.fields.length} answered
          </p>
        </div>
        <Fields form={form} current={current} onSave={stage === "talk" ? null : save} />

        <div className="finish">
          {stage === "talk" ? (
            <button
              type="button"
              disabled={reading || form.fields.length === 0}
              onClick={(e) => {
                // The second click of a double click on "Go back to talking" lands here.
                if (e.detail > 1) return;
                call?.end();
                show("review");
              }}
            >
              Check answers
            </button>
          ) : (
            <>
              <button
                type="button"
                className="primary"
                disabled={missing > 0 || gone}
                onClick={() => void download()}
              >
                Download filled form
              </button>
              {missing > 0 && (
                <p>
                  {missing} {missing === 1 ? "answer is" : "answers are"} still needed.
                </p>
              )}
              <button
                type="button"
                onClick={() => {
                  setFinished(null);
                  show("talk");
                }}
              >
                Go back to talking
              </button>
              {stage === "done" && (
                <button type="button" onClick={onLeave}>
                  Start another form
                </button>
              )}
              <p role="status">
                {stage === "done" ? "Your filled form is in your downloads." : ""}
              </p>
            </>
          )}
        </div>
      </div>
    </main>
  );
}
