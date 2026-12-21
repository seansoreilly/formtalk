import { Component, type ReactNode } from "react";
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
      <main className="start">
        <p className="notice notice-bad" role="alert">
          Something went wrong on this page.{" "}
          {recall("formtalk-form") && "Your answers are still saved."}
        </p>
        <button type="button" onClick={() => location.reload()}>
          Reload
        </button>
      </main>
    );
  }
}
