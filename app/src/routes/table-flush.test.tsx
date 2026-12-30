import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { client } from "@/client/client.gen";

import { TooltipProvider } from "@/components/ui/tooltip";
import Diary from "./Diary";
import Pieces from "./Pieces";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;
// Node fetch needs an absolute base for the generated client.
client.setConfig({ baseUrl: "http://localhost" });

function piece(id: number, composer: string) {
  return {
    auditions: [],
    composer,
    difficulty: 1,
    hasActive: true,
    id,
    kind: "solo",
    level: 2,
    movement: "",
    pool: [],
    prep: 0.5,
    work: "Work",
  };
}

function piecesPage(page: number, composer: string) {
  return {
    auditions: [],
    filterAudition: 0,
    filterKind: "",
    page,
    pages: 2,
    pieces: [piece(page, composer)],
    search: "",
    total: 2,
  };
}

function diaryPage(page: number, date: string, filtered = false) {
  return {
    chips: [
      {
        id: 7,
        level: 2,
        name: "ChipA",
        past: false,
        prep: 0.5,
        selected: filtered,
      },
    ],
    days: [{ date, minutes: 30, mockMean: null, mocks: 0, pieces: 2 }],
    filtered,
    page,
    pages: 2,
    prepMap: [],
    prepMapMobile: [],
    stats: {
      auditions: [],
      confWeeks: [],
      coverage: [],
      dist: [],
      distPieces: 0,
      streak: 0,
      weekCounts: [],
      weeks: [],
    },
  };
}

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), {
    headers: { "content-type": "application/json" },
  });
}

let root: Root | undefined;
let container: HTMLDivElement | undefined;
let navigate: (to: string) => void = () => {};

function NavCapture() {
  navigate = useNavigate();
  return null;
}

async function renderAt(path: string, element: React.ReactNode) {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () => {
    root?.render(
      <QueryClientProvider client={client}>
        <TooltipProvider delayDuration={0}>
          <MemoryRouter initialEntries={[path]}>
            <NavCapture />
            <Routes>
              <Route path="*" element={element} />
            </Routes>
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    );
  });
  for (
    let i = 0;
    i < 50 && container.querySelector('[aria-busy="true"]');
    i++
  ) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
  return container;
}

async function go(to: string) {
  await act(async () => {
    navigate(to);
  });
}

afterEach(async () => {
  await act(async () => root?.unmount());
  container?.remove();
  vi.unstubAllGlobals();
});

/** First response resolves at once; later ones wait for release(). */
function stubFetch(first: unknown, next: unknown) {
  let release: () => void = () => {};
  let calls = 0;
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => {
      calls += 1;
      if (calls === 1) return json(first);
      await new Promise<void>((resolve) => {
        release = resolve;
      });
      return json(next);
    }),
  );
  return async () => {
    await act(async () => release());
    for (
      let i = 0;
      i < 50 && container?.querySelector('[aria-busy="true"]');
      i++
    ) {
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0));
      });
    }
  };
}

describe("table flush on page/filter change", () => {
  it("pieces: page change flushes stale rows live, filters stay", async () => {
    const release = stubFetch(
      piecesPage(1, "AlphaComposer"),
      piecesPage(2, "BetaComposer"),
    );
    const el = await renderAt("/pieces", <Pieces />);
    expect(el.textContent).toContain("AlphaComposer");

    await go("/pieces?page=2");
    expect(el.textContent).not.toContain("AlphaComposer");
    expect(el.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(el.querySelector("#pieces-search")).not.toBeNull();

    await release();
    expect(el.textContent).toContain("BetaComposer");
  });

  it("pieces: filter change flushes stale rows live", async () => {
    const release = stubFetch(
      piecesPage(1, "AlphaComposer"),
      piecesPage(1, "GammaComposer"),
    );
    const el = await renderAt("/pieces", <Pieces />);
    expect(el.textContent).toContain("AlphaComposer");

    await go("/pieces?kind=solo");
    expect(el.textContent).not.toContain("AlphaComposer");
    expect(el.querySelector('[aria-busy="true"]')).not.toBeNull();

    await release();
    expect(el.textContent).toContain("GammaComposer");
  });

  it("diary: page change flushes stale days live, chips stay", async () => {
    const release = stubFetch(
      diaryPage(1, "2026-12-01"),
      diaryPage(2, "2026-11-01"),
    );
    const el = await renderAt("/diary", <Diary />);
    expect(el.innerHTML).toContain("/diary/day/2026-12-01");

    await go("/diary?page=2");
    expect(el.innerHTML).not.toContain("/diary/day/2026-12-01");
    expect(el.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(el.textContent).toContain("ChipA");

    await release();
    expect(el.innerHTML).toContain("/diary/day/2026-11-01");
  });

  it("diary: filter change flushes stale days live, chips stay", async () => {
    const release = stubFetch(
      diaryPage(1, "2026-12-01"),
      diaryPage(1, "2026-10-01", true),
    );
    const el = await renderAt("/diary", <Diary />);
    expect(el.innerHTML).toContain("/diary/day/2026-12-01");

    await go("/diary?c=7");
    expect(el.innerHTML).not.toContain("/diary/day/2026-12-01");
    expect(el.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(el.textContent).toContain("ChipA");

    await release();
    expect(el.innerHTML).toContain("/diary/day/2026-10-01");
  });
});
