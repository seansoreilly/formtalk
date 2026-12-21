import type { ReactElement, ReactNode } from "react";

export function Header({ children }: { children?: ReactNode }): ReactElement {
  return (
    <header className="flex flex-wrap items-center gap-x-6 gap-y-1 px-4 py-3 desk:px-9">
      <strong className="text-2xl text-primary">FormTalk</strong>
      <p>Demo only. Use made-up details.</p>
      {children}
    </header>
  );
}
