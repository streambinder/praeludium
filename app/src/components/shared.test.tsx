import { describe, expect, it } from "vitest";

import { setLang } from "@/lib/i18n";
import { errorMessage } from "./shared";

describe("errorMessage", () => {
  it("translates the message key with its arguments", () => {
    setLang("en");
    expect(
      errorMessage({
        code: "coefficient_invalid",
        messageKey: "err.coefficient",
        messageArgs: ["urgencyK"],
      }),
    ).toBe("invalid coefficient: urgencyK");
  });

  it("translates the keys that moved from the backend catalog", () => {
    setLang("it");
    expect(errorMessage({ messageKey: "err.origin_forbidden" })).toBe(
      "controllo origine fallito",
    );
    expect(errorMessage({ messageKey: "err.mail_not_configured" })).toBe(
      "posta non configurata",
    );
  });

  it("falls back to the internal error text", () => {
    setLang("en");
    expect(errorMessage(new Error("boom"))).toBe("internal error");
    expect(errorMessage({ messageKey: "err.unknown_key" })).toBe(
      "internal error",
    );
    expect(errorMessage(null)).toBe("internal error");
  });
});
