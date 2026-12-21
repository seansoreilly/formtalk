import { Component, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Notice } from "./Notice";
import { recall } from "./storage";

interface Props {
  children: ReactNode;
}

/** Shows a way back if the page breaks, instead of going blank. */
export class Safety extends Component<Props, { broken: boolean }> {
  override state = { broken: false };

  static getDerivedStateFromError(): { broken: boolean } {
    return { broken: true };
  }

  override render(): ReactNode {
    if (!this.state.broken) return this.props.children;
    return (
      <main className="mx-auto grid max-w-3xl justify-items-start gap-4 p-6">
        <Notice bad>
          Something went wrong on this page.{" "}
          {recall("formtalk-form") && "Your answers are still saved."}
        </Notice>
        <Button type="button" onClick={() => location.reload()}>
          Reload
        </Button>
      </main>
    );
  }
}
