import { type ReactElement, type ReactNode, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import * as api from "./api";
import { Header } from "./Header";

/** When the Google and Microsoft pages linked below were last read. */
const CHECKED = "21 December 2026";

export function Privacy(): ReactElement {
  const [settings, setSettings] = useState<api.Settings | null>(null);
  useEffect(() => {
    document.title = "How your data is handled - FormTalk";
    api.settings().then(setSettings, () => undefined);
  }, []);
  return (
    <>
      <Header>
        <Button asChild variant="link" className="px-0">
          <a href="/">Go to the start page</a>
        </Button>
      </Header>
      <PrivacyText settings={settings} />
    </>
  );
}

/** Every claim here describes what the code does. If the code changes, change this too. */
export function PrivacyText({ settings }: { settings: api.Settings | null }): ReactElement {
  return (
    <main className="mx-auto grid max-w-3xl gap-6 px-4 pt-4 pb-12 text-lg">
      <h1 className="text-4xl font-bold tracking-tight">How your data is handled</h1>

      <Part title="The short version">
        <List>
          <li>
            FormTalk keeps your form and answers in memory while you use them. It deletes them after
            30 minutes without use, and after 2 hours at most.
          </li>
          <li>FormTalk doesn't save recordings or transcripts of what you say.</li>
          <li>
            To talk with you and read your form, FormTalk can send data to Google and Microsoft.
            They keep their own copies for a time, and deleting your form here doesn't delete those.
          </li>
          <li>FormTalk has no accounts, adverts, tracking or cookies.</li>
        </List>
      </Part>

      <Part title="What FormTalk keeps">
        <List>
          <li>
            <b>Your PDF and answers</b> are held in the server's memory. They aren't written to a
            disk or database. They go after 30 minutes without use, 2 hours after you upload the
            form even if you are still using it, or as soon as you choose “Close and delete this
            form”. Closing the tab doesn't delete them early.
          </li>
          <li>
            <b>Your voice and the conversation</b> pass through the server and aren't saved there.
          </li>
          <li>
            <b>Your internet address</b> is held in memory to limit uploads and wrong access codes.
            It stops counting after ten minutes and is cleared soon after.
          </li>
          <li>
            <b>Logs</b> record a random form number, the internal names of the form's questions,
            whether each answer was accepted, timings and errors. FormTalk doesn't log your answers.
          </li>
        </List>
      </Part>

      <Part title="What goes to Google">
        {settings?.practice && (
          <p>
            <b>This copy of FormTalk isn't connected to Google.</b> It is in practice mode, with a
            scripted helper on the server. The rest of this section applies only when Google is
            connected.
          </p>
        )}
        <p>
          Google's Gemini service runs the voice conversation and helps to word the questions. It
          gets:
        </p>
        <List>
          <li>
            the wording of your form, which can include anything already printed or typed on it.
            This is sent when you upload, before you start talking
          </li>
          <li>sound from your microphone during a call, unless you mute it</li>
          <li>answers and questions you type during a call</li>
          <li>each answer that is checked during a call.</li>
        </List>
        <p>Corrections you type into the list of answers aren't sent to Google.</p>
        <p>
          {settings?.keeps_calls
            ? "Google keeps the conversation, including sound, for up to 24 hours so that a dropped call can carry on. "
            : "FormTalk asks Google not to keep the conversation for carrying on a dropped call. If a call drops, FormTalk starts a new one from the answers it holds. "}
          Google also keeps some data to look for misuse, and says it does so for 55 days.
        </p>
        <p>
          What else Google does depends on the plan used by whoever runs this copy. On the free
          plan, Google can use the data to improve its products, and people may read it. On a paid
          plan, Google says it doesn't use the data to improve its products. The data may be handled
          outside Australia on either plan.
        </p>
      </Part>

      <Part title="What goes to Microsoft">
        {settings?.documents === false && (
          <p>
            <b>This copy of FormTalk isn't connected to Microsoft's form reader.</b> The rest of
            this section applies only when it is connected.
          </p>
        )}
        <p>
          Microsoft's Azure AI Document Intelligence reads the printed labels on your form. It gets
          the whole PDF when you upload it, unless the file is too large for it. It doesn't get your
          voice or the answers you give to FormTalk.
        </p>
        <p>
          Microsoft keeps the PDF and what it read for 24 hours, then deletes both. It says it
          doesn't use them for any other purpose.
        </p>
      </Part>

      <Part title="What stays in your browser">
        <List>
          <li>
            The tab remembers which form is open, and the access code if you entered one, so that
            you can reload the page. Closing the tab normally clears both.
          </li>
          <li>
            The filled form you download is a file on your device. FormTalk can't delete it, so take
            care on a shared computer.
          </li>
          <li>The microphone is used only during a call, and your browser asks you first.</li>
        </List>
      </Part>

      <Part title="What you can do">
        <List>
          <li>Choose “Close and delete this form” when you finish.</li>
          <li>Mute the microphone, or refuse it and type your answers instead.</li>
          <li>Try one of the sample forms rather than your own.</li>
        </List>
      </Part>

      <Part title="Questions">
        <p>
          Email{" "}
          <a
            className="text-primary underline underline-offset-4 hover:text-foreground"
            href="mailto:sean@stepthrough.au"
          >
            sean@stepthrough.au
          </a>{" "}
          if you have a question about how FormTalk handles your data.
        </p>
      </Part>

      <Part title="Where this comes from">
        <p>
          What FormTalk does is taken from its code. What Google and Microsoft do is taken from
          their own pages, read on {CHECKED}. They may have changed since.
        </p>
        <List>
          <Source href="https://ai.google.dev/gemini-api/terms">Gemini API terms</Source>
          <Source href="https://ai.google.dev/gemini-api/docs/usage-policies">
            Gemini API checks for misuse
          </Source>
          <Source href="https://ai.google.dev/gemini-api/docs/zdr">
            How long the Gemini API keeps data
          </Source>
          <Source href="https://learn.microsoft.com/en-us/azure/ai-foundry/responsible-ai/document-intelligence/data-privacy-security">
            Data and privacy in Document Intelligence
          </Source>
        </List>
      </Part>
    </main>
  );
}

function Part({ title, children }: { title: string; children: ReactNode }): ReactElement {
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <h2>{title}</h2>
        </CardTitle>
      </CardHeader>
      <CardContent className="grid gap-3">{children}</CardContent>
    </Card>
  );
}

function List({ children }: { children: ReactNode }): ReactElement {
  return <ul className="grid list-disc gap-2 pl-6">{children}</ul>;
}

function Source({ href, children }: { href: string; children: ReactNode }): ReactElement {
  return (
    <li>
      <a className="text-primary underline underline-offset-4 hover:text-foreground" href={href}>
        {children}
      </a>
    </li>
  );
}
