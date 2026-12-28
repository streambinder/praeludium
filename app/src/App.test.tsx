import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";

import App from "./App";

describe("App scaffold", () => {
  it("renders the placeholder surface", () => {
    const html = renderToString(<App />);
    expect(html).toContain("Praeludium");
    expect(html).toContain("Placeholder");
  });
});
