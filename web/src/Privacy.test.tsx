import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import type { Settings } from "./api";
import { PrivacyText } from "./Privacy";

const show = (settings: Settings | null): string =>
  renderToStaticMarkup(<PrivacyText settings={settings} />);
const connected: Settings = {
  practice: false,
  documents: true,
  access_code: false,
  max_mb: 10,
  max_pages: 10,
};

test("says a service isn't connected only when the server says so", () => {
  const google = "connected to Google.";
  const microsoft = "connected to Microsoft";
  for (const settings of [null, connected]) {
    expect(show(settings)).not.toContain(google);
    expect(show(settings)).not.toContain(microsoft);
  }
  // The two are set up separately, so practice mode can still send forms to Microsoft.
  const practice = show({ ...connected, practice: true });
  expect(practice).toContain(google);
  expect(practice).not.toContain(microsoft);
  const noReader = show({ ...connected, documents: false });
  expect(noReader).toContain(microsoft);
  expect(noReader).not.toContain(google);
});
