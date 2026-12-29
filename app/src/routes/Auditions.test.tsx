import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { AuditionRow, AuditionsPage } from "@/client/types.gen";
import { setLang } from "@/lib/i18n";
import Auditions from "./Auditions";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const state = vi.hoisted(() => ({
  page: null as unknown,
}));

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getAuditionsOptions: () => ({
    queryKey: ["auditions"],
    queryFn: async () => state.page,
  }),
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
  name: string,
  date: string,
  enrolled: boolean,
): AuditionRow {
  return {
    audition: {
      city: "Città",
      date,
      enrolled,
      id,
      instrument: "Cello",
      level: 2,
      name,
      note: "",
      obligationRole: "",
      optional: false,
      past: date < "2027-01-01",
      prep: 0.5,
      role: "Fila",
      roundName: "",
      segmentLabels: [],
      theaterName: name,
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
        <MemoryRouter>
          <Auditions />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  });
  await flush();
  await flush();
}

beforeEach(() => {
  setLang("it");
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
        row(2, "Teatro B: Cello (Fila)", "2027-03-01", false),
        row(1, "Teatro A: Cello (Fila)", "2027-02-01", true),
      ],
      past: [row(3, "Teatro C: Cello (Fila)", "2026-12-01", true)],
    });

    const text = container.textContent ?? "";
    const order = [
      "Teatro A: Cello (Fila)",
      "Concorsi futuri",
      "Teatro B: Cello (Fila)",
      "Concorsi passati",
      "Teatro C: Cello (Fila)",
    ].map((label) => text.indexOf(label));
    expect(order.every((index) => index >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    // The enrolled audition appears once: not repeated in the future block.
    expect(text.split("Teatro A: Cello (Fila)")).toHaveLength(2);
  });

  it("shows the future block without the empty state when none are enrolled", async () => {
    await render({
      today: "2027-01-01",
      upcoming: [row(2, "Teatro B: Cello (Fila)", "2027-03-01", false)],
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
