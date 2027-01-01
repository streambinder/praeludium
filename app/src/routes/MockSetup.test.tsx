import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter, Route, Routes } from "react-router";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Audition } from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setLang } from "@/lib/i18n";
import MockSetup from "./MockSetup";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const state = vi.hoisted(() => ({
  create: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("react-router", async (importOriginal) => {
  const actual = await importOriginal<typeof import("react-router")>();
  return { ...actual, useNavigate: () => state.navigate };
});

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getMockSetupOptions: () => ({
    queryKey: ["mock-setup"],
    queryFn: async () => ({ audition: audition(), rounds: [] }),
  }),
  postMockMutation: () => ({ mutationFn: state.create }),
}));

function audition(): Audition {
  return {
    city: "Example",
    date: "2027-01-09",
    enrolled: true,
    excerpt: "",
    id: 3,
    instrument: "cello",
    level: 2,
    name: "Example audition",
    note: "",
    obligationRole: "",
    optional: false,
    past: false,
    prep: 0.5,
    role: "Fila",
    roundName: "",
    segmentLabels: [],
    theaterName: "Example hall",
    weight: 3,
  };
}

let container: HTMLDivElement;
let root: Root;

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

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
          <MemoryRouter initialEntries={["/auditions/3/mock"]}>
            <Routes>
              <Route path="/auditions/:id/mock" element={<MockSetup />} />
            </Routes>
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    );
  });
  await flush();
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

async function setCount(value: string) {
  const el = field<HTMLInputElement>("mock-count");
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )?.set?.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function chooseSample() {
  const radio = container.querySelector<HTMLInputElement>(
    'input[name="mode"][value="sample"]',
  );
  if (!radio) throw new Error("missing sample radio");
  await act(async () => {
    radio.click();
  });
}

async function submit() {
  const form = field("mock-count").closest("form");
  if (!form) throw new Error("missing form");
  await act(async () => {
    form.dispatchEvent(
      new Event("submit", { bubbles: true, cancelable: true }),
    );
  });
}

beforeEach(() => {
  setLang("en");
  vi.clearAllMocks();
  state.create.mockResolvedValue({ mock: { id: 7 } });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("mock setup form", () => {
  it("shows the standard audition card", async () => {
    await render();
    expect(container.textContent).toContain("Example hall (Fila)");
    expect(container.textContent).toContain("Enrolled");
    expect(
      container.querySelector('[aria-label="Confidence 50%"]'),
    ).not.toBeNull();
  });

  it("toasts confirmation and navigates on success", async () => {
    await render();
    await chooseSample();
    await setCount("9");
    await submit();
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Mock started");
    expect(state.navigate).toHaveBeenCalledWith("/auditions/3/mock/7");
  });

  it("toasts the error and keeps fields on failure", async () => {
    state.create.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await render();
    await chooseSample();
    await setCount("9");
    await submit();
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(state.navigate).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("mock-count").value).toBe("9");
    const radio = container.querySelector<HTMLInputElement>(
      'input[name="mode"][value="sample"]',
    );
    expect(radio?.checked).toBe(true);
  });
});
