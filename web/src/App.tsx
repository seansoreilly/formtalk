import { DownloadIcon, MicIcon, MicOffIcon, SendIcon, SquareIcon, UploadIcon } from "lucide-react";
import { type FormEvent, type ReactElement, useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import * as api from "./api";
import { Call } from "./call";
import { addCaption, endTurn, type Line } from "./captions";
import { Fields } from "./Fields";
import { Header } from "./Header";
import { Notice } from "./Notice";
import { PageView } from "./PageView";
import { recall, remember } from "./storage";

const messageOf = (e: unknown): string =>
  e instanceof Error ? e.message : "Something went wrong. Try again.";

export function App(): ReactElement {
  const [settings, setSettings] = useState<api.Settings | null>(null);
  const [view, setView] = useState<api.FormView | null>(null);
  const [code, setCode] = useState(() => recall("formtalk-code") ?? "");

  // A reload picks up the same form.
  const [saved, setSaved] = useState(() => recall("formtalk-form"));
  const [stuck, setStuck] = useState("");
  const [left, setLeft] = useState(false);

  const forget = useCallback((): void => {
    remember("formtalk-form", null);
    remember("formtalk-review", null);
    setSaved(null);
    setStuck("");
    setLeft(true);
  }, []);
  const restore = useCallback((): void => {
    if (!saved) return;
    setStuck("");
    api.view(saved).then(setView, (e: unknown) => {
      if (e instanceof api.Gone) forget();
      else setStuck(messageOf(e));
    });
  }, [saved, forget]);
  useEffect(() => void api.settings().then(setSettings, () => undefined), []);
  useEffect(restore, [restore]);

  const open = (next: api.FormView): void => {
    remember("formtalk-code", code);
    remember("formtalk-form", next.form.form_id);
    setView(next);
  };

  return (
    <>
      <Header>
        <Button asChild variant="link" className="px-0">
          {/* A new tab, because leaving this page would end a call. */}
          <a href="/privacy" target="_blank" rel="noreferrer">
            How your data is handled
            <span className="sr-only">(opens in a new tab)</span>
          </a>
        </Button>
      </Header>
      {view ? (
        <Workspace
          key={view.form.form_id}
          initial={view}
          settings={settings}
          onLeave={() => {
            forget();
            void api.forget(view.form.form_id);
            setView(null);
          }}
        />
      ) : saved ? (
        <main className="mx-auto grid max-w-3xl gap-4 p-6">
          {stuck ? (
            <>
              <Notice bad>Your form didn't open. {stuck}</Notice>
              <div className="flex flex-wrap items-center gap-3">
                <Button variant="outline" type="button" onClick={restore}>
                  Try again
                </Button>
                <Button variant="outline" type="button" onClick={forget}>
                  Start another form
                </Button>
              </div>
            </>
          ) : (
            <p role="status">Opening your form…</p>
          )}
        </main>
      ) : (
        <Start settings={settings} code={code} returning={left} onCode={setCode} onReady={open} />
      )}
    </>
  );
}

interface StartProps {
  settings: api.Settings | null;
  code: string;
  /** Another screen has just closed, taking the keyboard's place with it. */
  returning: boolean;
  onCode: (code: string) => void;
  onReady: (view: api.FormView) => void;
}

function Start({ settings, code, returning, onCode, onReady }: StartProps): ReactElement {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [over, setOver] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const problem = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (error) problem.current?.scrollIntoView({ block: "nearest" });
  }, [error]);
  useEffect(() => {
    if (returning) heading.current?.focus();
  }, [returning]);
  const locked = busy || (settings?.access_code === true && !code.trim());

  const open = async (file: Promise<Blob> | Blob): Promise<void> => {
    if (locked) return setError("Please enter the access code first.");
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
    <main className="mx-auto grid max-w-7xl items-center gap-x-16 gap-y-8 px-4 py-6 desk:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)] desk:px-9 desk:py-14">
      <div className="grid gap-4 text-xl">
        <h1
          className="mb-2 text-[clamp(2.25rem,4.6vw,4rem)] leading-[1.02] font-bold tracking-tight text-balance"
          ref={heading}
          tabIndex={-1}
        >
          Say it. We’ll write it on the form.
        </h1>
        <p>
          Give FormTalk a PDF form. It asks you each question out loud, checks your answers, and
          hands back the same form, filled in.
        </p>
        <p>Not sure what a question means? Just ask. The answer comes from the form's own notes.</p>
        {settings?.access_code && (
          <div className="grid gap-1.5">
            <Label htmlFor="code">Access code</Label>
            <Input
              id="code"
              value={code}
              autoComplete="off"
              onChange={(e) => onCode(e.target.value)}
            />
          </div>
        )}
        <p className="text-base">No form handy? Try a sample.</p>
        <div className="flex flex-wrap gap-3">
          <Button
            variant="outline"
            type="button"
            disabled={locked}
            onClick={() => void open(api.sample("patient-registration.pdf"))}
          >
            Patient registration
          </Button>
          <Button
            variant="outline"
            type="button"
            disabled={locked}
            onClick={() => void open(api.sample("insurance-claim-scanned.pdf"))}
          >
            Scanned insurance claim
          </Button>
        </div>
      </div>
      <label
        className={`relative flex min-h-48 w-full cursor-pointer flex-col justify-end gap-1 rounded-xl border-2 border-dashed border-primary p-7 shadow-lg shadow-primary/10 transition-colors focus-within:outline-3 focus-within:outline-offset-3 focus-within:outline-ring hover:bg-secondary desk:min-h-[min(26rem,62vh)] ${over ? "bg-secondary" : "bg-card"}`}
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
        <span className="mb-auto grid gap-2.5" aria-hidden="true">
          {[
            ["Full name", "Jane Citizen"],
            ["Date of birth", "03/03/1985"],
            ["State", "NSW"],
          ].map(([label, answer]) => (
            <span key={label} className="grid grid-cols-[8rem_1fr] items-center">
              {label}
              <b className="rounded-md bg-answered px-3 py-1.5">{answer}</b>
            </span>
          ))}
        </span>
        <span className="mt-6 flex items-center gap-3 text-3xl font-bold text-primary">
          <UploadIcon className="size-7 shrink-0" aria-hidden="true" />
          {busy ? "Opening your form…" : "Choose a PDF form"}
        </span>
        <span>
          or drop it here. Up to {settings?.max_mb ?? 10} MB and {settings?.max_pages ?? 10} pages.
        </span>
        <input
          className="pointer-events-none absolute inset-0 size-full opacity-0"
          type="file"
          accept="application/pdf"
          disabled={locked}
          onChange={(e) => {
            const file = e.target.files?.[0];
            // Lets the same file be chosen again after an error.
            e.target.value = "";
            if (file) void open(file);
          }}
        />
      </label>
      <Sharing settings={settings} />
      {error && (
        // On a phone the drop zone pushes this below the screen, so bring it into view.
        <div className="desk:col-span-2" ref={problem}>
          <Notice bad>{error}</Notice>
        </div>
      )}
    </main>
  );
}

/** Says where a form goes before anyone chooses one. Nothing to say if it stays here. */
function Sharing({ settings }: { settings: api.Settings | null }): ReactElement | null {
  const google = settings ? !settings.practice : false;
  const microsoft = settings?.documents === true;
  if (!google && !microsoft) return null;
  const who = [google && "Google", microsoft && "Microsoft"].filter(Boolean).join(" and ");
  return (
    <p className="text-base desk:col-span-2">
      To read your form{google ? " and talk with you" : ""}, FormTalk sends data to {who}, which may
      handle it outside Australia.{" "}
      <a
        className="text-primary underline underline-offset-4 hover:text-foreground"
        href="/privacy"
      >
        How your data is handled
      </a>
    </p>
  );
}

interface WorkspaceProps {
  initial: api.FormView;
  settings: api.Settings | null;
  onLeave: () => void;
}

type Stage = "talk" | "review" | "done";

function Workspace({ initial, settings, onLeave }: WorkspaceProps): ReactElement {
  const [view, setView] = useState(initial);
  // A reload keeps the review screen. The downloaded copy is gone by then, so "done" isn't kept.
  const [stage, setStage] = useState<Stage>(() =>
    recall("formtalk-review") === initial.form.form_id ? "review" : "talk",
  );
  const [lines, setLines] = useState<Line[]>([]);
  const [call, setCall] = useState<Call | null>(null);
  const [live, setLive] = useState(false);
  const [muted, setMuted] = useState(false);
  const [noMicrophone, setNoMicrophone] = useState(false);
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
  const starter = useRef<HTMLButtonElement>(null);
  const { form, reading, notices } = view;
  const id = form.form_id;
  useEffect(() => remember("formtalk-review", stage === "talk" ? null : id), [stage, id]);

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
    if (live) (settings?.practice || noMicrophone ? typing : captions).current?.focus();
  }, [live, settings, noMicrophone]);
  const reviewing = stage !== "talk";
  const wasReviewing = useRef(reviewing);
  useEffect(() => {
    if (wasReviewing.current === reviewing) return;
    wasReviewing.current = reviewing;
    answers.current?.focus();
  }, [reviewing]);
  useEffect(() => {
    // "Stop talking" has just gone. Leave the keyboard alone if it is anywhere else.
    // The review screen has no "Keep talking" button, so go to the answers there.
    if (!call && document.activeElement === document.body)
      (starter.current ?? answers.current)?.focus();
  }, [call]);

  useEffect(() => () => active.current?.end(), []);
  useEffect(() => () => void (finished && URL.revokeObjectURL(finished)), [finished]);

  const update = useCallback((field: api.Field) => {
    setView((v) => ({
      ...v,
      form: { ...v.form, fields: v.form.fields.map((f) => (f.id === field.id ? field : f)) },
    }));
  }, []);

  const listen = (to: Call): void => {
    setProblem("");
    to.startMicrophone().then(
      () => setNoMicrophone(false),
      () => {
        setNoMicrophone(true);
        setProblem("The microphone isn't available. You can type your answers instead.");
      },
    );
  };

  const start = (): void => {
    setProblem("");
    setLines([]);
    const next = new Call(id, {
      ready: () => {
        setLive(true);
        if (!settings?.practice) listen(next);
      },
      caption: (who, text) => setLines((l) => addCaption(l, who, text)),
      turnComplete: () => setLines(endTurn),
      field: update,
      // Never away from a finished form, or out of a box someone is typing in.
      review: () => setStage((now) => (now === "talk" ? "review" : now)),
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
        setNoMicrophone(false);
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
    const needed = form.fields.find(api.isNeeded);
    // A disabled button can't be reached by keyboard, so the button leads to what is missing.
    if (needed) return document.getElementById(`edit-${needed.id}`)?.focus();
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
      setStage("review");
      failed(e);
    } finally {
      // Long enough to swallow a double click.
      setTimeout(() => {
        saving.current = false;
      }, 800);
    }
  };

  const open = form.fields.filter((f) => !f.value && f.status !== "skipped");
  const missing = form.fields.filter(api.isNeeded).length;
  // Answers changed on the review screen don't move the agent on, so skip a question already done.
  const waiting = open.find((f) => f.id === asking) ?? open[0];
  const current = live ? (waiting?.id ?? null) : null;
  const answered = form.fields.filter((f) => f.value).length;
  const agent = lines.findLast((l) => l.who === "agent");
  const user = lines.findLast((l) => l.who === "user");

  return (
    <main className="grid items-start gap-8 px-4 pt-2 pb-12 desk:grid-cols-[minmax(0,1.15fr)_minmax(22rem,1fr)] desk:px-9">
      <div className="grid grid-cols-[minmax(0,1fr)] gap-5 wrap-break-word">
        <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
          <h1 className="text-3xl font-bold" ref={title} tabIndex={-1}>
            {form.title}
          </h1>
          <Button type="button" variant="link" className="px-0" onClick={onLeave}>
            Close and delete this form
          </Button>
        </div>
        {notices.map((notice) => (
          <Notice key={notice}>{notice}</Notice>
        ))}
        {gone && (
          <Notice bad>
            <p>
              This form has been deleted from the server. Forms are kept for 30 minutes after you
              last use them, and 2 hours at most.
            </p>
            <Button type="button" variant="outline" onClick={onLeave}>
              Choose a form again
            </Button>
          </Notice>
        )}
        {problem && !gone && <Notice bad>{problem}</Notice>}

        {/* The call goes on during the review, so people can hear and stop it. */}
        {(stage === "talk" || call) && (
          <section aria-label="Conversation">
            <Card className="bg-secondary">
              <CardContent className="grid grid-cols-[minmax(0,1fr)] gap-4">
                {call ? (
                  <>
                    <div
                      className="flex min-h-44 flex-col justify-end gap-3 wrap-anywhere"
                      ref={captions}
                      tabIndex={-1}
                    >
                      {user && (
                        <p className="max-w-[85%] self-end rounded-xl rounded-br-sm bg-card px-4 py-2 ring-1 ring-border">
                          You: {user.text}
                        </p>
                      )}
                      <p className="max-h-56 overflow-auto text-[clamp(1.5rem,2.4vw,2rem)] leading-tight">
                        {agent?.text ?? "Connecting…"}
                      </p>
                      {/* Screen readers hear whole sentences rather than fragments. */}
                      <p className="sr-only" aria-live="polite">
                        {agent?.done ? agent.text : ""}
                      </p>
                    </div>
                    <form className="grid gap-1.5" onSubmit={send}>
                      <Label htmlFor="typed">Type instead</Label>
                      <div className="flex gap-2">
                        <Input
                          id="typed"
                          ref={typing}
                          value={typed}
                          autoComplete="off"
                          onChange={(e) => setTyped(e.target.value)}
                        />
                        <Button type="submit" disabled={!live}>
                          <SendIcon data-icon="inline-start" aria-hidden="true" />
                          Send
                        </Button>
                      </div>
                    </form>
                    <div className="flex flex-wrap items-center gap-3">
                      {settings?.practice ? null : noMicrophone ? (
                        <Button variant="outline" type="button" onClick={() => listen(call)}>
                          Try the microphone again
                        </Button>
                      ) : (
                        <Button
                          type="button"
                          variant={muted ? "default" : "outline"}
                          aria-pressed={muted}
                          onClick={() => {
                            call.mute(!muted);
                            setMuted(!muted);
                          }}
                        >
                          {muted ? (
                            <MicOffIcon data-icon="inline-start" aria-hidden="true" />
                          ) : (
                            <MicIcon data-icon="inline-start" aria-hidden="true" />
                          )}
                          Mute microphone
                        </Button>
                      )}
                      <Button variant="outline" type="button" onClick={() => call.end()}>
                        <SquareIcon
                          className="fill-current"
                          data-icon="inline-start"
                          aria-hidden="true"
                        />
                        Stop talking
                      </Button>
                    </div>
                  </>
                ) : (
                  <>
                    {settings?.practice && (
                      <Notice>
                        Practice mode: a scripted helper is standing in for the voice agent, so type
                        your answers.
                      </Notice>
                    )}
                    <Button
                      type="button"
                      ref={starter}
                      size="lg"
                      className="justify-self-start"
                      disabled={reading || form.fields.length === 0}
                      onClick={start}
                    >
                      <MicIcon data-icon="inline-start" aria-hidden="true" />
                      {reading
                        ? "Reading your form…"
                        : answered > 0
                          ? "Keep talking"
                          : "Start talking"}
                    </Button>
                  </>
                )}
              </CardContent>
            </Card>
          </section>
        )}

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-baseline justify-between gap-x-4">
              <CardTitle>
                <h2 ref={answers} tabIndex={-1}>
                  {stage === "talk" ? "Your answers" : "Check your answers"}
                </h2>
              </CardTitle>
              <p>
                {answered} of {form.fields.length} answered
              </p>
            </div>
            {/* The words above say the same. Some screen readers beep at every step of a bar. */}
            <Progress
              aria-hidden="true"
              value={(answered / Math.max(form.fields.length, 1)) * 100}
            />
          </CardHeader>
          <CardContent>
            <Fields form={form} current={current} onSave={stage === "talk" ? null : save} />
          </CardContent>
        </Card>

        <div className="flex flex-wrap items-center gap-3">
          {stage === "talk" ? (
            <Button
              variant="outline"
              type="button"
              disabled={reading || form.fields.length === 0}
              onClick={(e) => {
                // The second click of a double click on "Go back to talking" lands here.
                if (e.detail > 1) return;
                call?.end();
                setStage("review");
              }}
            >
              Check answers
            </Button>
          ) : (
            <>
              <Button type="button" size="lg" disabled={gone} onClick={() => void download()}>
                <DownloadIcon data-icon="inline-start" aria-hidden="true" />
                Download filled form
              </Button>
              {missing > 0 && (
                <p>
                  {missing} {missing === 1 ? "answer is" : "answers are"} still needed.
                </p>
              )}
              <Button
                variant="outline"
                type="button"
                onClick={() => {
                  setFinished(null);
                  setStage("talk");
                }}
              >
                Go back to talking
              </Button>
              {stage === "done" && (
                <Button variant="outline" type="button" onClick={onLeave}>
                  Start another form
                </Button>
              )}
              <p role="status">
                {stage === "done" ? "Your filled form is in your downloads." : ""}
              </p>
            </>
          )}
        </div>
      </div>
      <div className="paper overflow-auto rounded-xl bg-card shadow-lg shadow-primary/10 ring-1 ring-border desk:order-first desk:sticky desk:top-4 desk:max-h-[calc(100vh-2rem)]">
        <PageView
          source={finished ?? `${api.path(id)}/original`}
          fields={form.fields}
          current={current}
          marks={!finished}
        />
      </div>
    </main>
  );
}
