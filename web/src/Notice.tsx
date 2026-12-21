import { InfoIcon, TriangleAlertIcon } from "lucide-react";
import type { ReactElement, ReactNode } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";

interface Props {
  /** Something went wrong. Screen readers announce it straight away. */
  bad?: boolean;
  children: ReactNode;
}

export function Notice({ bad = false, children }: Props): ReactElement {
  return (
    <Alert variant={bad ? "destructive" : "default"} role={bad ? "alert" : "note"}>
      {bad ? <TriangleAlertIcon aria-hidden="true" /> : <InfoIcon aria-hidden="true" />}
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}
