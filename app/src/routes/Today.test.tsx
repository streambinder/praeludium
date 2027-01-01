import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type {
  Audition,
  Piece,
  PlanItem,
  Today as TodayData,
} from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setLang } from "@/lib/i18n";
import Today from "./Today";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const state = vi.hoisted(() => ({
  today: null as unknown,
  session: vi.fn(),
  availability: vi.fn(),
  baseline: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getTodayOptions: () => ({
    queryKey: ["today"],
    queryFn: async () => state.today,
  }),
  getTodayQueryKey: () => ["today"],
  postSessionMutation: () => ({ mutationFn: state.session }),
  postSessionSkipMutation: () => ({ mutationFn: vi.fn() }),
  postAvailabilityMutation: () => ({ mutationFn: state.availability }),
  deleteAvailabilityHandlerMutation: () => ({ mutationFn: vi.fn() }),
  putBaselineMutation: () => ({ mutationFn: state.baseline }),
}));

function audition(overrides: Partial<Audition> = {}): Audition {
  return {
    city: "Roma",
    date: "2027-01-10",
    enrolled: true,
    excerpt: "Excerpt A",
    id: 7,
    instrument: "Violoncello",
    level: 3,
    name: "Teatro Esempio Violoncello",
    note: "Note A",
    obligationRole: "",
    optional: false,
    past: false,
    prep: 0.6,
    role: "Violoncello",
    roundName: "",
    segmentLabels: [],
    theaterName: "Teatro Esempio",
    weight: 1,
    ...overrides,
  };
}

function piece(id: number, overrides: Partial<Piece> = {}): Piece {
  return {
    auditions: [],
    composer: "Example",
    difficulty: 3,
    hasActive: true,
    id,
    kind: "solo",
    level: 2,
    movement: "",
    pool: [],
    prep: 0.5,
    work: `Study ${id}`,
    ...overrides,
  };
}

function planItem(overrides: Partial<PlanItem> = {}): PlanItem {
  return {
    base: 1,
    conf: 2,
    confRated: true,
    days: 10,
    diff: 1,
    hidden: 0,
    leader: null,
    logged: 0,
    minutes: 20,
    need: 1,
    piece: piece(1),
    pool: [],
    practiced: false,
    recency: 1,
    rest: 1,
    score: 1,
    segments: [
      {
        alias: "",
        endKind: "",
        endOffset: 0,
        endValue: "",
        id: 9,
        label: "Part",
        pieceId: 1,
        startKind: "",
        startOffset: 0,
        startValue: "",
      },
    ],
    since: 1,
    sinceNever: false,
    upcoming: [],
    urgency: 1,
    ...overrides,
  };
}

function todayData(overrides: Partial<TodayData> = {}): TodayData {
  return {
    baseline: [],
    baselineDone: 0,
    baselineTotal: 0,
    budget: 120,
    budgetPct: 0,
    busy: [],
    date: "2026-12-29",
    doneCount: 0,
    extraDone: [],
    free: [],
    hasAvailability: false,
    items: [],
    logged: 0,
    loggedPct: 0,
    mocks: [],
    noBudget: false,
    openCount: 0,
    pieces: [piece(1)],
    planTotal: 0,
    ranked: [],
    readiness: [],
    segments: [{ pieceId: 1, segments: [{ id: 9, label: "Part" }] }],
    skipped: [],
    ...overrides,
  };
}

let container: HTMLDivElement;
let root: Root;

async function render() {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  const client = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });
  await act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <TooltipProvider delayDuration={0}>
          <MemoryRouter>
            <Today />
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    );
  });
  await flush();
}

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function until(condition: () => boolean) {
  for (let i = 0; i < 50 && !condition(); i += 1) {
    await flush();
  }
  expect(condition()).toBe(true);
}

function field<T extends HTMLElement>(id: string): T {
  const el = container.querySelector<T>(`#${id}`);
  if (!el) throw new Error(`missing field ${id}`);
  return el;
}

async function setValue(id: string, value: string) {
  const el = field<HTMLInputElement | HTMLSelectElement>(id);
  const proto =
    el instanceof HTMLSelectElement
      ? HTMLSelectElement.prototype
      : HTMLInputElement.prototype;
  await act(async () => {
    Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(el, value);
    el.dispatchEvent(
      new Event(el instanceof HTMLSelectElement ? "change" : "input", {
        bubbles: true,
      }),
    );
  });
}

async function submit(id: string) {
  const form = field(id).closest("form");
  if (!form) throw new Error(`missing form for ${id}`);
  await act(async () => {
    form.dispatchEvent(
      new Event("submit", { bubbles: true, cancelable: true }),
    );
  });
}

beforeEach(() => {
  setLang("en");
  vi.clearAllMocks();
  state.today = todayData();
  state.session.mockResolvedValue({});
  state.availability.mockResolvedValue({});
  state.baseline.mockResolvedValue({});
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("manual session form", () => {
  async function fill() {
    await render();
    await setValue("manual-piece", "1");
    await setValue("manual-minutes", "45");
    await setValue("manual-date", "2026-12-28");
    await setValue("manual-confidence", "5");
    await setValue("manual-bpm", "90");
    await setValue("manual-segment", "9");
  }

  it("toasts confirmation and wipes fields on success", async () => {
    await fill();
    await submit("manual-piece");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Session logged");
    expect(toast.error).not.toHaveBeenCalled();
    expect(field<HTMLSelectElement>("manual-piece").value).toBe("");
    expect(field<HTMLInputElement>("manual-minutes").value).toBe("10");
    expect(field<HTMLInputElement>("manual-date").value).toBe("2026-12-29");
    expect(field<HTMLInputElement>("manual-confidence").value).toBe("3");
    expect(field<HTMLInputElement>("manual-bpm").value).toBe("");
    expect(container.querySelector("#manual-segment")).toBeNull();
  });

  it("toasts the error and keeps fields on failure", async () => {
    state.session.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await fill();
    await submit("manual-piece");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLSelectElement>("manual-piece").value).toBe("1");
    expect(field<HTMLInputElement>("manual-minutes").value).toBe("45");
    expect(field<HTMLInputElement>("manual-date").value).toBe("2026-12-28");
    expect(field<HTMLInputElement>("manual-confidence").value).toBe("5");
    expect(field<HTMLInputElement>("manual-bpm").value).toBe("90");
    expect(field<HTMLSelectElement>("manual-segment").value).toBe("9");
  });
});

describe("plan card session form", () => {
  async function fill() {
    state.today = todayData({
      hasAvailability: true,
      items: [planItem()],
      openCount: 1,
      planTotal: 20,
    });
    await render();
    await setValue("minutes-1", "35");
    await setValue("confidence-1", "5");
    await setValue("bpm-1", "120");
    await setValue("segment-1", "9");
    await setValue("note-1", "hello");
  }

  it("toasts confirmation and wipes fields on success", async () => {
    await fill();
    await submit("note-1");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Session logged");
    expect(field<HTMLInputElement>("minutes-1").value).toBe("20");
    expect(field<HTMLInputElement>("confidence-1").value).toBe("2");
    expect(field<HTMLInputElement>("bpm-1").value).toBe("");
    expect(field<HTMLSelectElement>("segment-1").value).toBe("");
    expect(field<HTMLInputElement>("note-1").value).toBe("");
  });

  it("toasts the error and keeps fields on failure", async () => {
    state.session.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await fill();
    await submit("note-1");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("minutes-1").value).toBe("35");
    expect(field<HTMLInputElement>("confidence-1").value).toBe("5");
    expect(field<HTMLInputElement>("bpm-1").value).toBe("120");
    expect(field<HTMLSelectElement>("segment-1").value).toBe("9");
    expect(field<HTMLInputElement>("note-1").value).toBe("hello");
  });
});

describe("availability form", () => {
  async function fill() {
    await render();
    await setValue("avail-start", "10:00");
    await setValue("avail-end", "13:00");
    await setValue("avail-label", "morning");
  }

  it("toasts confirmation and wipes fields on success", async () => {
    await fill();
    await submit("avail-label");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Window added");
    expect(field<HTMLInputElement>("avail-start").value).toBe("09:00");
    expect(field<HTMLInputElement>("avail-end").value).toBe("12:00");
    expect(field<HTMLInputElement>("avail-label").value).toBe("");
  });

  it("toasts the error and keeps fields on failure", async () => {
    state.availability.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await fill();
    await submit("avail-label");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("avail-start").value).toBe("10:00");
    expect(field<HTMLInputElement>("avail-end").value).toBe("13:00");
    expect(field<HTMLInputElement>("avail-label").value).toBe("morning");
  });
});

describe("baseline form", () => {
  async function fill() {
    state.today = todayData({ baseline: [piece(1)], baselineTotal: 1 });
    await render();
    await setValue("baseline-1", "4");
  }

  it("toasts confirmation and keeps the saved value", async () => {
    await fill();
    await submit("baseline-1");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Assessment saved");
    expect(field<HTMLInputElement>("baseline-1").value).toBe("4");
  });

  it("toasts the error and keeps the value on failure", async () => {
    state.baseline.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await fill();
    await submit("baseline-1");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("baseline-1").value).toBe("4");
  });
});

describe("standard cards", () => {
  it("renders plan, readiness, strip and done identities", async () => {
    const upcoming = [audition()];
    state.today = todayData({
      hasAvailability: true,
      items: [
        planItem({ upcoming }),
        planItem({
          piece: piece(2),
          practiced: true,
          logged: 30,
          upcoming,
        }),
      ],
      openCount: 1,
      planTotal: 20,
      ranked: [
        planItem({
          piece: piece(3),
          pool: [piece(3), piece(4)],
          hidden: 2,
          upcoming,
        }),
      ],
      readiness: [
        {
          audition: audition(),
          date: "2027-01-10",
          days: 12,
          id: 7,
          name: "Teatro Esempio Violoncello",
          pct: 73,
          pieces: 4,
        },
      ],
      doneCount: 2,
      extraDone: [{ piece: piece(5, { auditions: upcoming }), logged: 15 }],
      skipped: [
        {
          piece: piece(6, { auditions: upcoming }),
          auto: false,
          sessionIds: [],
        },
      ],
    });
    await render();
    const text = container.textContent ?? "";

    // Plan card: standard title, pin by the title, kind,
    // excerpt and note, shared audition chip.
    const planTitle = container.querySelector("h3");
    expect(planTitle?.textContent).toContain("Example — Study 1");
    expect(planTitle?.className).not.toContain("text-2xl");
    expect(
      container.querySelector('button[aria-label="Confidence 50%"]'),
    ).not.toBeNull();
    expect(text).toContain("solo");
    expect(text).toContain("Excerpt A");
    expect(text).toContain("Note A");
    expect(text).toContain("Teatro Esempio (Violoncello)");

    // Readiness: audition card identity, bar kept, no
    // visible preparation percent.
    const auditionLink = container.querySelector('a[href="/auditions/7"]');
    expect(auditionLink?.textContent).toBe("Teatro Esempio (Violoncello)");
    expect(text).toContain("Enrolled");
    expect(text).toContain("Roma");
    expect(text).toContain("in 12 days");
    expect(text).toContain("4 pieces");
    expect(text).not.toContain("73%");
    expect(
      container.querySelector('[role="progressbar"][aria-valuenow="73"]'),
    ).not.toBeNull();
    expect(
      container.querySelector('button[aria-label="Confidence 60%"]'),
    ).not.toBeNull();

    // Strip pool card: both pool titles, optional and
    // hidden badges, width constraint on the card.
    expect(text).toContain("Example — Study 3");
    expect(text).toContain("Example — Study 4");
    expect(text).toContain("Optional");
    expect(text).toContain("+ 2 hidden");
    const stripCard = container.querySelector(".snap-start");
    expect(stripCard?.className).toContain("w-[85%]");
    expect(stripCard?.className).toContain("sm:w-72");

    // Done, extra done and skipped: badge in actions,
    // one pin per card and no dot inside the badge.
    expect(text).toContain("30m");
    expect(text).toContain("15m");
    expect(text).toContain("skipped");
    const pins = container.querySelectorAll(
      'button[aria-label^="Confidence "]',
    );
    // Plan, done, strip, extra, skipped pieces at 50%,
    // readiness audition and the five audition chips
    // (plan, done, strip, extra, skipped) at 60%:
    // no card carries a second, duplicated dot.
    const piecePins = container.querySelectorAll(
      'button[aria-label="Confidence 50%"]',
    );
    expect(piecePins.length).toBe(5);
    expect(pins.length).toBe(11);
  });

  it("shows today's mock entry in the done section, as in the diary", async () => {
    state.today = todayData({
      mocks: [
        {
          auditionId: 7,
          auditionName: "Teatro Esempio Violoncello",
          mean: 4,
          mockId: 11,
          rated: 3,
          roundName: "Finale",
          skipped: 1,
          total: 4,
        },
      ],
    });
    await render();
    const text = container.textContent ?? "";
    expect(text).toContain("Done and skipped");
    expect(text).toContain("1 mock audition");
    expect(text).toContain("Mock audition · Teatro Esempio Violoncello");
    expect(text).toContain("average 4.0/5");
    expect(text).toContain("3 of 4");
    expect(text).toContain("1 skipped");
    expect(text).toContain("Finale");
    const link = container.querySelector('a[href="/auditions/7/mock/11"]');
    expect(link).not.toBeNull();
  });

  it("renders the baseline identity with its pin", async () => {
    state.today = todayData({
      baseline: [piece(1, { auditions: [audition()] })],
      baselineTotal: 1,
    });
    await render();
    const text = container.textContent ?? "";
    expect(text).toContain("Example — Study 1");
    expect(text).toContain("solo");
    expect(text).toContain("Teatro Esempio (Violoncello)");
    expect(
      container.querySelector('button[aria-label="Confidence 50%"]'),
    ).not.toBeNull();
  });
});
