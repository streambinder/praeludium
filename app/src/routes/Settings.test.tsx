import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Audition, Settings as SettingsData } from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setLang } from "@/lib/i18n";
import Settings from "./Settings";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const state = vi.hoisted(() => ({
  settings: null as unknown,
  coeffs: vi.fn(),
  language: vi.fn(),
  instruments: vi.fn(),
  password: vi.fn(),
  logout: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getSettingsOptions: () => ({
    queryKey: ["settings"],
    queryFn: async () => state.settings,
  }),
  getSettingsQueryKey: () => ["settings"],
  getAuditionsQueryKey: () => ["auditions"],
  getMeQueryKey: () => ["me"],
  getInstrumentsOptions: () => ({
    queryKey: ["instruments"],
    queryFn: async () => [
      { id: 1, name: "Cello" },
      { id: 2, name: "Violin" },
    ],
  }),
  putSettingsMutation: () => ({ mutationFn: state.coeffs }),
  putLanguageMutation: () => ({ mutationFn: state.language }),
  putProfileInstrumentsMutation: () => ({ mutationFn: state.instruments }),
  postPasswordChangeMutation: () => ({ mutationFn: state.password }),
}));

vi.mock("@/lib/auth", () => ({
  useAuth: () => ({
    pending: false,
    me: {
      email: "user@example.com",
      email_verified: true,
      instruments: [{ id: 1, name: "Cello" }],
      profile_complete: true,
    },
    emailEnabled: true,
    registrationsEnabled: true,
    markRegistrationsClosed: vi.fn(),
    logout: state.logout,
  }),
}));

function settingsData(overrides: Partial<SettingsData> = {}): SettingsData {
  return {
    auditions: [],
    coeffs: {
      diffBoost: 1,
      diffHorizon: 1,
      recencyCap: 2,
      urgencyHorizon: 30,
      urgencyK: 1,
    },
    language: "en",
    languageChoice: "en",
    recordingsCount: 0,
    recordingsSizeBytes: 0,
    ...overrides,
  };
}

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
    weight: 9.75,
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
          <MemoryRouter>
            <Settings />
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
  state.settings = settingsData();
  state.coeffs.mockImplementation(async () => {
    const data = settingsData({
      coeffs: {
        diffBoost: 1,
        diffHorizon: 1,
        recencyCap: 2,
        urgencyHorizon: 30,
        urgencyK: 2.5,
      },
    });
    state.settings = data;
    return data;
  });
  state.instruments.mockImplementation(async () => ({
    email: "user@example.com",
    email_verified: true,
    instruments: [
      { id: 1, name: "Cello" },
      { id: 2, name: "Violin" },
    ],
    profile_complete: true,
  }));
  state.password.mockImplementation(async () => ({
    messageKey: "auth.generic_message",
  }));
  state.language.mockImplementation(async () => {
    const data = settingsData({ language: "it", languageChoice: "it" });
    state.settings = data;
    return data;
  });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("coefficients form", () => {
  it("toasts confirmation and keeps the saved values", async () => {
    await render();
    await setValue("settings-urgencyK", "2.5");
    await submit("settings-urgencyK");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Settings saved");
    expect(field<HTMLInputElement>("settings-urgencyK").value).toBe("2.5");
  });

  it("toasts the error and keeps the edits on failure", async () => {
    state.coeffs.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await render();
    await setValue("settings-urgencyK", "2.5");
    await submit("settings-urgencyK");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("settings-urgencyK").value).toBe("2.5");
  });
});

describe("language form", () => {
  it("toasts confirmation in the new language and keeps the choice", async () => {
    await render();
    await setValue("settings-language", "it");
    await submit("settings-language");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(toast.success).toHaveBeenCalledWith("Impostazioni salvate");
    await flush();
    expect(field<HTMLSelectElement>("settings-language").value).toBe("it");
  });

  it("toasts the error and keeps the choice on failure", async () => {
    state.language.mockRejectedValue({
      messageKey: "err.internal",
      messageArgs: [],
    });
    await render();
    await setValue("settings-language", "de");
    await submit("settings-language");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.error).toHaveBeenCalledWith("internal error");
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLSelectElement>("settings-language").value).toBe("de");
  });
});

describe("audition priorities", () => {
  it("shows the standard card with dot and enrolled badge, no weight", async () => {
    state.settings = settingsData({ auditions: [audition()] });
    await render();
    expect(container.textContent).toContain("Example hall (Fila)");
    expect(container.textContent).toContain("Enrolled");
    expect(container.textContent).not.toContain("9.75");
    expect(
      container.querySelector('[aria-label="Confidence 50%"]'),
    ).not.toBeNull();
  });
});

describe("account section", () => {
  it("shows the account email and logs out", async () => {
    await render();
    expect(container.textContent).toContain("user@example.com");
    const button = [...container.querySelectorAll("button")].find(
      (el) => el.textContent === "Log out",
    );
    await act(async () => button?.click());
    expect(state.logout).toHaveBeenCalled();
  });

  it("saves instruments prefilled from me and toasts", async () => {
    await render();
    await until(
      () => container.querySelectorAll('input[type="checkbox"]').length === 2,
    );
    const boxes = [
      ...container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]'),
    ];
    expect(boxes.map((box) => box.checked)).toEqual([true, false]);
    await act(async () => boxes[1].click());
    const form = boxes[0].closest("form");
    await act(async () => {
      form?.dispatchEvent(
        new Event("submit", { bubbles: true, cancelable: true }),
      );
    });
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(state.instruments.mock.calls[0][0]).toEqual({
      body: { instrument_ids: [1, 2] },
    });
    expect(toast.success).toHaveBeenCalledWith("Instruments saved.");
  });

  it("keeps at least one instrument selected", async () => {
    await render();
    await until(
      () => container.querySelectorAll('input[type="checkbox"]').length === 2,
    );
    const boxes = [
      ...container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]'),
    ];
    await act(async () => boxes[0].click());
    expect(container.textContent).toContain("Select at least one instrument.");
    const submitButton = boxes[0]
      .closest("form")
      ?.querySelector<HTMLButtonElement>('button[type="submit"]');
    expect(submitButton?.disabled).toBe(true);
  });

  it("changes the password and toasts", async () => {
    await render();
    await setValue("settings-current-password", "old-password-1");
    await setValue("settings-new-password", "new-password-1");
    await submit("settings-new-password");
    await until(() => vi.mocked(toast.success).mock.calls.length > 0);
    expect(state.password.mock.calls[0][0]).toEqual({
      body: {
        current_password: "old-password-1",
        new_password: "new-password-1",
      },
    });
    expect(toast.success).toHaveBeenCalledWith("Password changed.");
  });

  it("toasts the error and keeps fields on wrong current password", async () => {
    state.password.mockRejectedValue({
      code: "invalid_credentials",
      messageKey: "err.invalid_credentials",
    });
    await render();
    await setValue("settings-current-password", "wrong-password");
    await setValue("settings-new-password", "new-password-1");
    await submit("settings-new-password");
    await until(() => vi.mocked(toast.error).mock.calls.length > 0);
    expect(toast.success).not.toHaveBeenCalled();
    expect(field<HTMLInputElement>("settings-current-password").value).toBe(
      "wrong-password",
    );
    expect(field<HTMLInputElement>("settings-new-password").value).toBe(
      "new-password-1",
    );
  });
});
