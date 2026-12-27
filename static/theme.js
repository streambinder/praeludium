// Colour scheme, three states: system (default, nothing
// stored), light and dark (stored choice wins over the
// system). The toggle cycles system, light, dark. This
// script runs before first paint, so no flash of the
// wrong scheme appears in any state.
(() => {
  const key = "praeludium-theme";
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const next = { system: "light", light: "dark", dark: "system" };

  function stored() {
    try {
      const value = localStorage.getItem(key);
      return value === "light" || value === "dark" ? value : "system";
    } catch {
      return "system";
    }
  }

  let current = stored();

  function apply() {
    const dark = current === "dark" || (current === "system" && media.matches);
    document.documentElement.classList.toggle("dark", dark);
    document.documentElement.dataset.themeState = current;
    for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
      meta.content = dark ? "#171008" : "#6e4522";
    }
    const toggle = document.querySelector("[data-theme-toggle]");
    const label =
      toggle?.dataset[`label${current[0].toUpperCase()}${current.slice(1)}`];
    if (label) toggle.setAttribute("aria-label", label);
  }

  apply();

  // In system state the page follows the system scheme
  // live; an explicit choice ignores it.
  media.addEventListener("change", () => {
    if (current === "system") apply();
  });

  document.addEventListener("click", (e) => {
    if (!e.target.closest("[data-theme-toggle]")) return;
    current = next[current];
    try {
      if (current === "system") {
        localStorage.removeItem(key);
      } else {
        localStorage.setItem(key, current);
      }
    } catch {
      // The choice still applies to this page.
    }
    apply();
  });

  // The toggle is parsed after this script, and htmx
  // swaps can replace it (language change): resync its
  // aria-label with the current state.
  document.addEventListener("DOMContentLoaded", apply);
  document.addEventListener("htmx:after:swap", apply);
})();
