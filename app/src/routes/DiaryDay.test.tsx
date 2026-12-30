import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getDiaryDayQueryKey } from "@/client/@tanstack/react-query.gen";
import { client } from "@/client/client.gen";
import type { DiaryDay as DiaryDayData, Piece } from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setLang } from "@/lib/i18n";
import DiaryDay from "./DiaryDay";

// React act() needs the test environment flag; no testing
// library is in the app dependencies.
(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const DATE = "2026-12-29";

function piece(id: number, work: string): Piece {
  return {
    auditions: [],
    composer: "Fake Composer",
    difficulty: 3,
    hasActive: true,
    id,
    kind: "excerpt",
    level: 2,
    movement: "",
    pool: [],
    prep: 0.5,
    work,
  };
}

/// A fake day server: two duplicate sessions on one piece and a
/// skipped card resting on two marker rows. DELETE removes a row
/// (or fails, when failDelete is set); GET rebuilds the day from
/// the rows that remain.
function fakeServer(failDelete = false) {
  const rows = new Set([11, 12, 21, 22]);
  const deleted: number[] = [];
  const day = (): DiaryDayData => {
    const sessions = [11, 12]
      .filter((id) => rows.has(id))
      .map((id) => ({
        confidence: 3,
        date: DATE,
        id,
        minutes: 30,
        note: "",
        pieceId: 1,
      }));
    const markers = [21, 22].filter((id) => rows.has(id));
    return {
      date: DATE,
      entries:
        sessions.length > 0
          ? [
              {
                level: 2,
                minutes: sessions.length * 30,
                movement: "",
                pieceId: 1,
                prep: 0.5,
                segmentLabels: [],
                sessions,
                title: "Fake Composer — Fake Work",
              },
            ]
          : [],
      minutes: sessions.length * 30,
      mocks: [],
      practiced: sessions.length > 0 ? 1 : 0,
      skipped:
        markers.length > 0
          ? [
              {
                auto: false,
                piece: {
                  ...piece(2, "Skipped Work"),
                  auditions: [
                    {
                      city: "Fake City",
                      date: "2027-01-15",
                      enrolled: true,
                      excerpt: "",
                      id: 7,
                      instrument: "Fake Instrument",
                      level: 2,
                      name: "Fake Theater Fake Instrument Fake Role",
                      note: "",
                      obligationRole: "",
                      optional: false,
                      past: false,
                      prep: 0.5,
                      role: "Fake Role",
                      roundName: "",
                      segmentLabels: [],
                      theaterName: "Fake Theater",
                      weight: 1,
                    },
                  ],
                },
                sessionIds: markers,
              },
            ]
          : [],
    };
  };
  const fetchMock = vi.fn(async (request: Request) => {
    const url = new URL(request.url);
    if (request.method === "DELETE") {
      const id = Number(url.pathname.split("/").pop());
      if (failDelete || !rows.has(id)) {
        return Response.json(
          {
            code: "not_found",
            message: "not found",
            messageArgs: [],
            messageKey: "err.not_found",
          },
          { status: 404 },
        );
      }
      rows.delete(id);
      deleted.push(id);
      return new Response(null, { status: 204 });
    }
    return Response.json(day());
  });
  return { day, deleted, fetchMock };
}

let root: Root | null = null;
let container: HTMLDivElement | null = null;

async function renderDay(day: DiaryDayData) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  queryClient.setQueryData(getDiaryDayQueryKey({ path: { date: DATE } }), day);
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root?.render(
      <QueryClientProvider client={queryClient}>
        <TooltipProvider delayDuration={0}>
          <MemoryRouter initialEntries={[`/diary/day/${DATE}`]}>
            <Routes>
              <Route path="/diary/day/:date" element={<DiaryDay />} />
            </Routes>
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    );
  });
  return container;
}

function deleteButtons(el: HTMLElement): HTMLButtonElement[] {
  return [...el.querySelectorAll("button")].filter(
    (button) => button.textContent === "Delete session",
  );
}

async function click(button: HTMLButtonElement) {
  await act(async () => {
    button.click();
    // Let the mutation and the day refetch settle.
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

describe("DiaryDay entry removal", () => {
  beforeEach(() => {
    setLang("en");
    client.setConfig({ baseUrl: "http://localhost" });
    vi.spyOn(window, "confirm").mockReturnValue(true);
  });

  afterEach(async () => {
    await act(async () => root?.unmount());
    container?.remove();
    root = null;
    container = null;
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("removes a session line and a skipped card, refetching the day", async () => {
    const server = fakeServer();
    vi.stubGlobal("fetch", server.fetchMock);
    const el = await renderDay(server.day());

    // Two session lines plus the skipped card.
    expect(deleteButtons(el)).toHaveLength(3);
    expect(el.textContent).toContain("1:00h logged");
    // The skipped card carries the standard audition chip.
    expect(el.textContent).toContain("Fake Theater (Fake Role)");

    await click(deleteButtons(el)[0]);
    expect(server.deleted).toEqual([11]);
    expect(deleteButtons(el)).toHaveLength(2);
    expect(el.textContent).toContain("30m logged");

    // The skipped card rests on two marker rows: both go.
    await click(deleteButtons(el)[1]);
    expect(server.deleted).toEqual([11, 21, 22]);
    expect(deleteButtons(el)).toHaveLength(1);
    expect(el.textContent).not.toContain("Skipped Work");
    expect(el.textContent).not.toContain("Fake Theater (Fake Role)");
  });

  it("keeps the entry and shows the error when removal fails", async () => {
    const server = fakeServer(true);
    vi.stubGlobal("fetch", server.fetchMock);
    const el = await renderDay(server.day());

    await click(deleteButtons(el)[0]);
    expect(server.deleted).toEqual([]);
    expect(deleteButtons(el)).toHaveLength(3);
    expect(el.querySelector('[role="alert"]')?.textContent).toContain(
      "not found",
    );
  });

  it("does nothing when the confirmation is declined", async () => {
    const server = fakeServer();
    vi.stubGlobal("fetch", server.fetchMock);
    vi.spyOn(window, "confirm").mockReturnValue(false);
    const el = await renderDay(server.day());

    await click(deleteButtons(el)[0]);
    expect(server.deleted).toEqual([]);
    expect(deleteButtons(el)).toHaveLength(3);
  });
});
