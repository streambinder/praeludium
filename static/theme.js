// Colour scheme: the stored choice wins, else the system
// scheme. This script runs before first paint, so no flash
// of the wrong scheme appears.
(() => {
  const key = "praeludium-theme";
  function stored() {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }
  function apply(choice) {
    const dark =
      choice === "dark" ||
      (choice !== "light" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.classList.toggle("dark", dark);
  }
  apply(stored());
  document.addEventListener("click", (e) => {
    if (!e.target.closest("[data-theme-toggle]")) return;
    const next = document.documentElement.classList.contains("dark")
      ? "light"
      : "dark";
    try {
      localStorage.setItem(key, next);
    } catch {
      // The choice still applies to this page.
    }
    apply(next);
  });
})();
