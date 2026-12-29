import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Piece, PlanItem, Today as TodayData } from "@/client/types.gen";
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

function piece(id: number): Piece {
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
  };
}

function planItem(): PlanItem {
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
        <MemoryRouter>
          <Today />
        </MemoryRouter>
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
    state.session.mockRejectedValue({ message: "boom" });
    await fill();
    await submit("manual-piece");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("boom");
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
    state.session.mockRejectedValue({ message: "boom" });
    await fill();
    await submit("note-1");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("boom");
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
    state.availability.mockRejectedValue({ message: "boom" });
    await fill();
    await submit("avail-label");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("boom");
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
    state.baseline.mockRejectedValue({ message: "boom" });
    await fill();
    await submit("baseline-1");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("boom");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("baseline-1").value).toBe("4");
  });
});
