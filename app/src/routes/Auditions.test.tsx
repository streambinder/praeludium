import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { AuditionRow, AuditionsPage } from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setLang } from "@/lib/i18n";
import Auditions from "./Auditions";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const state = vi.hoisted(() => ({
  page: null as unknown,
  allPage: null as unknown,
  options: [] as unknown[],
}));

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getAuditionsOptions: (options?: { query?: { all?: boolean } }) => {
    state.options.push(options);
    const all = options?.query?.all === true;
    return {
      queryKey: ["auditions", all],
      queryFn: async () => (all ? state.allPage : state.page),
    };
  },
  getAuditionsQueryKey: () => ["auditions"],
  getPiecesOptions: () => ({
    queryKey: ["pieces"],
    queryFn: async () => null,
  }),
  getSettingsQueryKey: () => ["settings"],
  getTodayQueryKey: () => ["today"],
  putAuditionsOrderMutation: () => ({ mutationFn: vi.fn() }),
}));

function row(
  id: number,
  theater: string,
  date: string,
  enrolled: boolean,
): AuditionRow {
  return {
    audition: {
      city: "Città",
      date,
      enrolled,
      excerpt: "",
      id,
      instrument: "Cello",
      level: 2,
      name: `${theater}: Cello (Fila)`,
      note: "",
      obligationRole: "",
      optional: false,
      past: date < "2027-01-01",
      prep: 0.5,
      role: "Fila",
      roundName: "",
      segmentLabels: [],
      theaterName: theater,
      weight: 3,
    },
    links: 0,
    pieces: 2,
  };
}

let container: HTMLDivElement;
let root: Root;

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function render(page: AuditionsPage) {
  state.page = page;
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <TooltipProvider delayDuration={0}>
          <MemoryRouter>
            <Auditions />
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    );
  });
  await flush();
  await flush();
}

beforeEach(() => {
  setLang("it");
  state.options = [];
  state.allPage = null;
});

afterEach(async () => {
  await act(async () => {
    root.unmount();
  });
  container.remove();
});

describe("Auditions blocks", () => {
  it("splits enrolled, future unenrolled and past into three blocks", async () => {
    await render({
      today: "2027-01-01",
      upcoming: [
        row(2, "Teatro B", "2027-03-01", false),
        row(1, "Teatro A", "2027-02-01", true),
      ],
      past: [row(3, "Teatro C", "2026-12-01", true)],
    });

    const text = container.textContent ?? "";
    const order = [
      "Teatro A (Fila)",
      "Concorsi futuri",
      "Teatro B (Fila)",
      "Concorsi passati",
      "Teatro C (Fila)",
    ].map((label) => text.indexOf(label));
    expect(order.every((index) => index >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    // The enrolled audition appears once: not repeated in the future block.
    expect(text.split("Teatro A (Fila)")).toHaveLength(2);
    expect(text).not.toContain("Teatro A: Cello");
    // No priority figure, days-left or counts on the card.
    expect(text).not.toContain("priorità 3");
    // The drag handle names the enrolled card by its title.
    expect(
      container.querySelector('button[aria-label="Riordina Teatro A (Fila)"]'),
    ).not.toBeNull();
  });

  it("shows the future block without the empty state when none are enrolled", async () => {
    await render({
      today: "2027-01-01",
      upcoming: [row(2, "Teatro B", "2027-03-01", false)],
      past: [],
    });

    const text = container.textContent ?? "";
    expect(text).toContain("Concorsi futuri");
    expect(text).not.toContain("Nessun concorso in arrivo.");
    expect(text).not.toContain("Concorsi passati");
  });

  it("keeps the empty state when there is nothing upcoming", async () => {
    await render({ today: "2027-01-01", upcoming: [], past: [] });

    const text = container.textContent ?? "";
    expect(text).toContain("Nessun concorso in arrivo.");
    expect(text).not.toContain("Concorsi futuri");
  });
});

describe("Auditions instrument filter", () => {
  it("defaults to my instruments and toggles to all", async () => {
    state.allPage = {
      today: "2027-01-01",
      upcoming: [
        row(1, "Teatro A", "2027-02-01", true),
        row(4, "Teatro D", "2027-04-01", false),
      ],
      past: [],
    };
    await render({
      today: "2027-01-01",
      upcoming: [row(1, "Teatro A", "2027-02-01", true)],
      past: [],
    });
    expect(state.options).toContain(undefined);
    expect(container.textContent).not.toContain("Teatro D");
    const toggle = [...container.querySelectorAll("button")].find(
      (el) => el.textContent === "Tutti gli strumenti",
    );
    expect(toggle).toBeTruthy();
    await act(async () => toggle?.click());
    await flush();
    await flush();
    expect(state.options).toContainEqual({ query: { all: true } });
    expect(container.textContent).toContain("Teatro D (Fila)");
    expect(toggle?.getAttribute("aria-pressed")).toBe("true");
  });
});
