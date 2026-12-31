import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import App from "@/App";
import { setLang } from "@/lib/i18n";
import { saveTimer, setTimerUser, timerKey } from "@/lib/timer";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const UNAUTHORIZED = {
  code: "unauthorized",
  messageKey: "err.unauthorized",
  message: "authentication required",
  messageArgs: [],
};

const COMPLETE_ME = {
  email: "user@example.com",
  email_verified: true,
  instruments: [{ id: 1, name: "Cello" }],
  profile_complete: true,
};
const INCOMPLETE_ME = {
  ...COMPLETE_ME,
  instruments: [],
  profile_complete: false,
};

const state = vi.hoisted(() => ({
  me: null as unknown,
  config: null as unknown,
  login: vi.fn(),
  register: vi.fn(),
  resend: vi.fn(),
  verify: vi.fn(),
  resetRequest: vi.fn(),
  resetConfirm: vi.fn(),
  profileSave: vi.fn(),
  logout: vi.fn(),
  settingsQuery: vi.fn(),
}));

vi.mock("./Today", () => ({
  default: () => <div>home page</div>,
}));

vi.mock("@/client/@tanstack/react-query.gen", () => ({
  getSettingsOptions: () => ({
    queryKey: [{ _id: "getSettings" }],
    queryFn: state.settingsQuery,
  }),
  getConfigOptions: () => ({
    queryKey: [{ _id: "getConfig" }],
    queryFn: async () => {
      if (state.config instanceof Error) throw state.config;
      return state.config;
    },
  }),
  getConfigQueryKey: () => [{ _id: "getConfig" }],
  getMeOptions: () => ({
    queryKey: [{ _id: "getMe" }],
    queryFn: async () => {
      if (
        state.me instanceof Error ||
        (state.me && typeof state.me === "object" && "code" in state.me)
      ) {
        throw state.me;
      }
      return state.me;
    },
  }),
  getMeQueryKey: () => [{ _id: "getMe" }],
  getInstrumentsOptions: () => ({
    queryKey: [{ _id: "getInstruments" }],
    queryFn: async () => [
      { id: 1, name: "Cello" },
      { id: 2, name: "Violin" },
    ],
  }),
  postLoginMutation: () => ({ mutationFn: state.login }),
  postRegisterMutation: () => ({ mutationFn: state.register }),
  postResendMutation: () => ({ mutationFn: state.resend }),
  postVerifyMutation: () => ({ mutationFn: state.verify }),
  postPasswordResetMutation: () => ({ mutationFn: state.resetRequest }),
  postPasswordResetConfirmMutation: () => ({
    mutationFn: state.resetConfirm,
  }),
  putProfileInstrumentsMutation: () => ({ mutationFn: state.profileSave }),
  postLogoutMutation: () => ({ mutationFn: state.logout }),
}));

let container: HTMLDivElement;
let root: Root;
let client: QueryClient;

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 5));
  });
}

async function render(path = "/") {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  client = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });
  await act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <MemoryRouter initialEntries={[path]}>
          <App />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  });
  await flush();
}

async function until(condition: () => boolean) {
  for (let i = 0; i < 200 && !condition(); i += 1) {
    await flush();
  }
  expect(condition()).toBe(true);
}

function text(): string {
  return container.textContent ?? "";
}

function field(id: string): HTMLInputElement {
  const el = container.querySelector<HTMLInputElement>(`#${id}`);
  if (!el) throw new Error(`missing field ${id}`);
  return el;
}

async function setValue(id: string, value: string) {
  const el = field(id);
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )?.set?.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function submitField(id: string) {
  const form = field(id).closest("form");
  await act(async () => {
    form?.dispatchEvent(
      new Event("submit", { bubbles: true, cancelable: true }),
    );
  });
}

async function clickButton(label: string) {
  const button = [...container.querySelectorAll("button")].find((el) =>
    el.textContent?.includes(label),
  );
  if (!button) throw new Error(`missing button ${label}`);
  await act(async () => button.click());
}

beforeEach(() => {
  setLang("en");
  vi.clearAllMocks();
  localStorage.clear();
  setTimerUser(null);
  window.history.replaceState(null, "", "/");
  state.me = UNAUTHORIZED;
  state.config = { email_auth_enabled: true, registrations_enabled: true };
  state.settingsQuery.mockImplementation(async () => ({
    language: "en",
    languageChoice: "en",
  }));
  state.login.mockImplementation(async () => COMPLETE_ME);
  state.register.mockImplementation(async () => ({ message: "ok" }));
  state.resend.mockImplementation(async () => ({ message: "ok" }));
  state.verify.mockImplementation(async () => ({ status: "verified" }));
  state.resetRequest.mockImplementation(async () => ({ message: "ok" }));
  state.resetConfirm.mockImplementation(async () => ({ message: "ok" }));
  state.profileSave.mockImplementation(async () => COMPLETE_ME);
  state.logout.mockImplementation(async () => {
    state.me = UNAUTHORIZED;
    return undefined;
  });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("landing without session", () => {
  it("shows login, no navigation, and fires no domain query", async () => {
    await render("/");
    await until(() => text().includes("Log in"));
    expect(field("login-email")).toBeTruthy();
    expect(container.querySelector("nav")).toBeNull();
    expect(state.settingsQuery).not.toHaveBeenCalled();
    expect(text()).toContain("Create account");
    expect(text()).toContain("Forgot your password?");
  });

  it("shows login for unknown routes", async () => {
    await render("/no-such-page");
    await until(() => Boolean(container.querySelector("#login-email")));
  });

  it("hides create-account when registrations are closed", async () => {
    state.config = { email_auth_enabled: true, registrations_enabled: false };
    await render("/");
    await until(() => Boolean(container.querySelector("#login-email")));
    expect(text()).not.toContain("Create account");
    expect(text()).toContain("Forgot your password?");
  });

  it("hides email actions on config error but keeps login", async () => {
    state.config = new Error("boom");
    await render("/");
    await until(() => Boolean(container.querySelector("#login-email")));
    expect(text()).not.toContain("Create account");
    expect(text()).not.toContain("Forgot your password?");
  });

  it("hides email actions when email auth is disabled", async () => {
    state.config = { email_auth_enabled: false, registrations_enabled: true };
    await render("/");
    await until(() => Boolean(container.querySelector("#login-email")));
    expect(text()).not.toContain("Create account");
    expect(text()).not.toContain("Forgot your password?");
  });

  it("shows create-account when the registrations field is missing", async () => {
    state.config = { email_auth_enabled: true };
    await render("/");
    await until(() => text().includes("Create account"));
  });
});

describe("registration", () => {
  it("registers and lands on the pending page with email prefilled", async () => {
    await render("/register");
    await until(() => Boolean(container.querySelector("#register-email")));
    await setValue("register-email", "new@example.com");
    await setValue("register-password", "long-password-1");
    await submitField("register-password");
    await until(() => text().includes("Confirm your email"));
    expect(state.register.mock.calls[0][0]).toEqual({
      body: {
        email: "new@example.com",
        password: "long-password-1",
        language: "en",
      },
    });
    expect(text()).toContain("confirmation email is on its way");
    expect(field("pending-email").value).toBe("new@example.com");
  });

  it("hides the form and shows the message on 403 registrations_disabled", async () => {
    state.register.mockRejectedValue({
      code: "registrations_disabled",
      messageKey: "err.registrations_disabled",
      message: "registrations are disabled",
      messageArgs: [],
    });
    await render("/register");
    await until(() => Boolean(container.querySelector("#register-email")));
    await setValue("register-email", "new@example.com");
    await setValue("register-password", "long-password-1");
    await submitField("register-password");
    await until(() => text().includes("registrations are disabled"));
    expect(container.querySelector("#register-email")).toBeNull();
  });

  it("pending page resends with a generic answer", async () => {
    await render("/auth/pending");
    await until(() => Boolean(container.querySelector("#pending-email")));
    expect(field("pending-email").value).toBe("");
    await setValue("pending-email", "new@example.com");
    await submitField("pending-email");
    await until(() => text().includes("If the address can receive mail"));
    expect(state.resend.mock.calls[0][0]).toEqual({
      body: { email: "new@example.com" },
    });
  });
});

describe("login", () => {
  it("shows the generic error and keeps fields on 401", async () => {
    state.login.mockRejectedValue({
      code: "invalid_credentials",
      messageKey: "err.invalid_credentials",
      message: "invalid email or password",
      messageArgs: [],
    });
    await render("/login");
    await until(() => Boolean(container.querySelector("#login-email")));
    await setValue("login-email", "user@example.com");
    await setValue("login-password", "wrong-password");
    await submitField("login-password");
    await until(() => text().includes("invalid email or password"));
    expect(field("login-email").value).toBe("user@example.com");
    expect(field("login-password").value).toBe("wrong-password");
  });

  it("sends an incomplete profile to setup, then home after save", async () => {
    state.login.mockImplementation(async () => INCOMPLETE_ME);
    await render("/login");
    await until(() => Boolean(container.querySelector("#login-email")));
    await setValue("login-email", "user@example.com");
    await setValue("login-password", "long-password-1");
    await submitField("login-password");
    await until(() => text().includes("Choose your instruments"));
    expect(text()).toContain("Log out");
    await until(
      () => container.querySelectorAll('input[type="checkbox"]').length === 2,
    );
    const boxes = [
      ...container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]'),
    ];
    const saveButton = [...container.querySelectorAll("button")].find((el) =>
      el.textContent?.includes("Save and continue"),
    );
    expect(saveButton?.disabled).toBe(true);
    await act(async () => boxes[0].click());
    expect(saveButton?.disabled).toBe(false);
    await act(async () => saveButton?.click());
    await until(() => text().includes("home page"));
    expect(state.profileSave.mock.calls[0][0]).toEqual({
      body: { instrument_ids: [1] },
    });
  });

  it("forgot password answers generically", async () => {
    await render("/login");
    await until(() => text().includes("Forgot your password?"));
    await clickButton("Forgot your password?");
    await setValue("reset-email", "user@example.com");
    await submitField("reset-email");
    await until(() => text().includes("If the address can receive mail"));
    expect(state.resetRequest.mock.calls[0][0]).toEqual({
      body: { email: "user@example.com" },
    });
  });
});

describe("token pages", () => {
  it("verify consumes only on explicit action and strips the fragment", async () => {
    window.history.replaceState(null, "", "/auth/verify#token=abc123");
    await render("/auth/verify#token=abc123");
    await until(() => text().includes("Confirm email"));
    expect(state.verify).not.toHaveBeenCalled();
    expect(window.location.hash).toBe("");
    await clickButton("Confirm email");
    await until(() => text().includes("Your email is confirmed"));
    expect(state.verify.mock.calls[0][0]).toEqual({
      body: { token: "abc123" },
    });
  });

  it("verify reports an already registered address", async () => {
    state.verify.mockImplementation(async () => ({
      status: "already_registered",
    }));
    await render("/auth/verify#token=abc123");
    await until(() => text().includes("Confirm email"));
    await clickButton("Confirm email");
    await until(() => text().includes("already has an account"));
  });

  it("verify without a token shows the invalid-link state", async () => {
    await render("/auth/verify");
    await until(() => text().includes("invalid or has expired"));
    expect(text()).toContain("Request a new link");
    expect(state.verify).not.toHaveBeenCalled();
  });

  it("reset keeps the form and token after a weak password", async () => {
    state.resetConfirm
      .mockRejectedValueOnce({
        code: "weak_password",
        messageKey: "err.weak_password",
        message: "password does not meet the policy",
        messageArgs: [],
      })
      .mockImplementation(async () => ({ message: "ok" }));
    window.history.replaceState(null, "", "/auth/reset#token=xyz789");
    await render("/auth/reset#token=xyz789");
    await until(() => Boolean(container.querySelector("#reset-password")));
    expect(window.location.hash).toBe("");
    await setValue("reset-password", "short");
    await submitField("reset-password");
    await until(() => text().includes("password does not meet the policy"));
    expect(field("reset-password").value).toBe("short");
    await setValue("reset-password", "long-password-1");
    await submitField("reset-password");
    await until(() => text().includes("Your password has been reset"));
    expect(state.resetConfirm.mock.calls.at(-1)?.[0]).toEqual({
      body: { token: "xyz789", password: "long-password-1" },
    });
  });

  it("reset with an invalid token shows the invalid-link state", async () => {
    state.resetConfirm.mockRejectedValue({
      code: "invalid_link",
      messageKey: "err.invalid_link",
      message: "invalid or expired link",
      messageArgs: [],
    });
    await render("/auth/reset#token=bad");
    await until(() => Boolean(container.querySelector("#reset-password")));
    await setValue("reset-password", "long-password-1");
    await submitField("reset-password");
    await until(() => text().includes("invalid or has expired"));
  });
});

describe("session states", () => {
  it("forces setup for an incomplete profile on any route", async () => {
    state.me = INCOMPLETE_ME;
    await render("/pieces");
    await until(() => text().includes("Choose your instruments"));
    expect(container.querySelector("nav")).toBeNull();
    expect(state.settingsQuery).not.toHaveBeenCalled();
  });

  it("logout clears user timers and domain cache, back to landing", async () => {
    state.me = COMPLETE_ME;
    setTimerUser("user@example.com");
    saveTimer("2026-12-31", 7, { acc: 1000, since: 0 });
    const ownKey = timerKey("2026-12-31", 7);
    localStorage.setItem(
      "praeludium-timer-other@example.com-2026-12-31-7",
      "{}",
    );
    await render("/");
    await until(() => text().includes("home page"));
    client.setQueryData([{ _id: "getToday" }], { secret: true });
    await clickButton("Log out");
    await until(() => Boolean(container.querySelector("#login-email")));
    expect(localStorage.getItem(ownKey)).toBeNull();
    expect(
      localStorage.getItem("praeludium-timer-other@example.com-2026-12-31-7"),
    ).toBe("{}");
    expect(client.getQueryData([{ _id: "getToday" }])).toBeUndefined();
  });

  it("a domain 401 returns to the landing page", async () => {
    state.me = COMPLETE_ME;
    await render("/");
    await until(() => text().includes("home page"));
    state.me = UNAUTHORIZED;
    await act(async () => {
      await client
        .fetchQuery({
          queryKey: [{ _id: "getToday" }],
          queryFn: async () => {
            throw UNAUTHORIZED;
          },
        })
        .catch(() => undefined);
    });
    await until(() => Boolean(container.querySelector("#login-email")));
  });

  it("a domain 403 profile_incomplete returns to setup", async () => {
    state.me = COMPLETE_ME;
    await render("/");
    await until(() => text().includes("home page"));
    state.me = INCOMPLETE_ME;
    await act(async () => {
      await client
        .fetchQuery({
          queryKey: [{ _id: "getToday" }],
          queryFn: async () => {
            throw {
              code: "profile_incomplete",
              messageKey: "err.profile_incomplete",
              message: "profile incomplete",
              messageArgs: [],
            };
          },
        })
        .catch(() => undefined);
    });
    await until(() => text().includes("Choose your instruments"));
  });
});

describe("token pages while logged in", () => {
  it("verify works with a complete profile", async () => {
    state.me = COMPLETE_ME;
    window.history.replaceState(null, "", "/auth/verify#token=abc123");
    await render("/auth/verify#token=abc123");
    await until(() => text().includes("Confirm email"));
    await clickButton("Confirm email");
    await until(() => text().includes("Your email is confirmed"));
    expect(state.verify.mock.calls[0][0]).toEqual({
      body: { token: "abc123" },
    });
  });

  it("reset works with a complete profile", async () => {
    state.me = COMPLETE_ME;
    window.history.replaceState(null, "", "/auth/reset#token=xyz789");
    await render("/auth/reset#token=xyz789");
    await until(() => Boolean(container.querySelector("#reset-password")));
    await setValue("reset-password", "long-password-1");
    await submitField("reset-password");
    await until(() => text().includes("Your password has been reset"));
  });

  it("verify and reset work with an incomplete profile", async () => {
    state.me = INCOMPLETE_ME;
    window.history.replaceState(null, "", "/auth/verify#token=abc123");
    await render("/auth/verify#token=abc123");
    await until(() => text().includes("Confirm email"));
    expect(text()).not.toContain("Choose your instruments");
  });

  it("reset works with an incomplete profile", async () => {
    state.me = INCOMPLETE_ME;
    window.history.replaceState(null, "", "/auth/reset#token=xyz789");
    await render("/auth/reset#token=xyz789");
    await until(() => Boolean(container.querySelector("#reset-password")));
    expect(text()).not.toContain("Choose your instruments");
  });

  it("pending still redirects home with a complete profile", async () => {
    state.me = COMPLETE_ME;
    await render("/auth/pending");
    await until(() => text().includes("home page"));
  });
});

describe("registrations latch", () => {
  it("a fresh config that opens registrations clears the latch", async () => {
    state.register.mockRejectedValue({
      code: "registrations_disabled",
      messageKey: "err.registrations_disabled",
      message: "registrations are disabled",
      messageArgs: [],
    });
    await render("/register");
    await until(() => Boolean(container.querySelector("#register-email")));
    await setValue("register-email", "new@example.com");
    await setValue("register-password", "long-password-1");
    await submitField("register-password");
    await until(() => text().includes("registrations are disabled"));
    expect(container.querySelector("#register-email")).toBeNull();
    // The config loaded before the 403 already said
    // registrations are open; the latch holds against
    // that stale answer.
    await flush();
    expect(container.querySelector("#register-email")).toBeNull();
    // A config fetched after the latch that says
    // registrations are open clears it.
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 15));
    });
    await act(async () => {
      await client.invalidateQueries({ queryKey: [{ _id: "getConfig" }] });
    });
    await until(() => Boolean(container.querySelector("#register-email")));
  });
});
