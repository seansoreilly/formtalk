/** What this tab remembers across a reload. Browsers can block storage, and then nothing is kept. */
type Key = "formtalk-form" | "formtalk-code" | "formtalk-review";

export function recall(key: Key): string | null {
  try {
    return sessionStorage.getItem(key);
  } catch {
    return null;
  }
}

export function remember(key: Key, value: string | null): void {
  try {
    if (value === null) sessionStorage.removeItem(key);
    else sessionStorage.setItem(key, value);
  } catch {
    // The app still works. A reload just starts again.
  }
}
