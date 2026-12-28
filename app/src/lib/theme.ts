export type ThemeState = "system" | "light" | "dark";

const KEY = "praeludium-theme";
const media = window.matchMedia("(prefers-color-scheme: dark)");
const listeners = new Set<() => void>();

function stored(): ThemeState {
  try {
    const value = localStorage.getItem(KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

let current: ThemeState = stored();

export function getTheme(): ThemeState {
  return current;
}

export function isDark(): boolean {
  return current === "dark" || (current === "system" && media.matches);
}

function apply(): void {
  const dark = isDark();
  document.documentElement.classList.toggle("dark", dark);
  document.documentElement.dataset.themeState = current;
  for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
    meta.setAttribute("content", dark ? "#171008" : "#6e4522");
  }
  for (const fn of listeners) fn();
}

export function cycleTheme(): void {
  current =
    current === "system" ? "light" : current === "light" ? "dark" : "system";
  try {
    if (current === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, current);
  } catch {
    // The choice still applies to this page.
  }
  apply();
}

export function subscribeTheme(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

media.addEventListener("change", () => {
  if (current === "system") apply();
});
apply();
