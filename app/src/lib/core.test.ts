import { describe, expect, it } from "vitest";

import { fmtNum, setLang, t, tn } from "./i18n";
import { cycleTheme, getTheme } from "./theme";
import {
  clearTimer,
  clearUserTimers,
  elapsedMs,
  fmtClock,
  loadTimer,
  saveTimer,
  setTimerUser,
  timerKey,
} from "./timer";

describe("timer store", () => {
  it("persists under the current key format", () => {
    saveTimer("2026-12-28", 7, { acc: 60_000, since: 0 });
    expect(localStorage.getItem(timerKey("2026-12-28", 7))).toContain("60000");
    expect(loadTimer("2026-12-28", 7).acc).toBe(60_000);
    clearTimer("2026-12-28", 7);
    expect(loadTimer("2026-12-28", 7)).toEqual({ acc: 0, since: 0 });
  });

  it("computes elapsed and clock format", () => {
    expect(elapsedMs({ acc: 1000, since: 5000 }, 6500)).toBe(2500);
    expect(fmtClock(65_000)).toBe("1:05");
    expect(fmtClock(0)).toBe("0:00");
  });

  it("scopes the storage key by user and clears only that user", () => {
    setTimerUser("user@example.com");
    expect(timerKey("2026-12-28", 7)).toContain("user@example.com");
    saveTimer("2026-12-28", 7, { acc: 5000, since: 0 });
    localStorage.setItem(
      "praeludium-timer-other@example.com-2026-12-28-7",
      "{}",
    );
    setTimerUser("other@example.com");
    expect(loadTimer("2026-12-28", 7)).toEqual({ acc: 0, since: 0 });
    clearUserTimers("user@example.com");
    expect(
      localStorage.getItem("praeludium-timer-user@example.com-2026-12-28-7"),
    ).toBeNull();
    expect(
      localStorage.getItem("praeludium-timer-other@example.com-2026-12-28-7"),
    ).toBe("{}");
    setTimerUser(null);
  });

  it("survives a corrupt entry", () => {
    localStorage.setItem(timerKey("2026-12-28", 9), "not json");
    expect(loadTimer("2026-12-28", 9)).toEqual({ acc: 0, since: 0 });
  });
});

describe("theme", () => {
  it("cycles system, light, dark, system", () => {
    localStorage.removeItem("praeludium-theme");
    cycleTheme();
    const first = getTheme();
    cycleTheme();
    const second = getTheme();
    cycleTheme();
    expect([first, second, getTheme()]).toContain("system");
    expect(new Set([first, second, getTheme()]).size).toBe(3);
  });
});

describe("i18n", () => {
  it("translates, pluralizes and formats per language", () => {
    setLang("it");
    expect(t("nav.today")).toBe("Oggi");
    expect(tn("pieces.count", 1)).toContain("1");
    expect(tn("pieces.count", 3)).toContain("3");
    expect(fmtNum(20.4)).toBe("20,4");
    setLang("en");
    expect(t("nav.today")).toBe("Today");
    expect(fmtNum(20.4)).toBe("20.4");
  });
});
