// Layout behaviour on every page: reveal-on-scroll for
// the budget bars, preparation tile label fitting,
// immediate tooltips, and range output labels.
// Re-initialises after an htmx swap.
(() => {
  document.documentElement.classList.add("js");
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (e.isIntersecting) {
          e.target.classList.add("in");
          io.unobserve(e.target);
        }
      }
    },
    { threshold: 0.1, rootMargin: "0px 0px -4% 0px" },
  );

  function fitTileLabels() {
    document.querySelectorAll(".ptile").forEach((tile) => {
      const span = tile.querySelector("span");
      if (!span) return;
      span.style.fontSize = "";
      let size = parseFloat(window.getComputedStyle(span).fontSize);
      const maxH = tile.clientHeight - 6;
      let guard = 80;
      while (
        (span.scrollHeight > maxH || span.scrollWidth > span.clientWidth + 1) &&
        size > 6 &&
        guard-- > 0
      ) {
        size -= 0.5;
        span.style.fontSize = `${size}px`;
      }
    });
  }

  function init() {
    document.querySelectorAll(".reveal:not(.in)").forEach((el) => {
      io.observe(el);
    });
    fitTileLabels();
  }

  // Immediate tooltip: one fixed element for every
  // [data-tooltip] target and preparation pin, shown on
  // hover and focus with no browser title delay. Fixed
  // positioning keeps it above cards and unclipped by
  // any ancestor overflow; it flips below near the top
  // edge and clamps inside the viewport.
  const tooltip = document.createElement("div");
  tooltip.className = "app-tooltip";
  tooltip.setAttribute("role", "tooltip");
  tooltip.hidden = true;
  document.body.appendChild(tooltip);
  let tooltipTarget = null;

  function tooltipText(el) {
    if (!el) return "";
    return el.dataset.tooltip || el.getAttribute("aria-label") || "";
  }

  function showTooltip(el) {
    const text = tooltipText(el);
    if (!text) return;
    tooltipTarget = el;
    tooltip.textContent = text;
    tooltip.hidden = false;
    const rect = el.getBoundingClientRect();
    const tip = tooltip.getBoundingClientRect();
    const margin = 8;
    let left = rect.left + rect.width / 2 - tip.width / 2;
    left = Math.max(
      margin,
      Math.min(left, window.innerWidth - tip.width - margin),
    );
    let top = rect.top - tip.height - margin;
    if (top < margin) top = rect.bottom + margin;
    tooltip.style.left = `${left}px`;
    tooltip.style.top = `${top}px`;
    tooltip.classList.add("show");
  }

  function hideTooltip(el) {
    if (el && tooltipTarget !== el) return;
    tooltipTarget = null;
    tooltip.classList.remove("show");
    tooltip.hidden = true;
  }

  function tipTarget(e) {
    return e.target.closest?.("[data-tooltip], .prep-pin");
  }

  document.addEventListener("mouseover", (e) => {
    const el = tipTarget(e);
    if (el && el !== tooltipTarget) showTooltip(el);
  });
  document.addEventListener("mouseout", (e) => {
    const el = tipTarget(e);
    if (el && !el.contains(e.relatedTarget)) hideTooltip(el);
  });
  document.addEventListener("focusin", (e) => {
    const el = tipTarget(e);
    if (el) showTooltip(el);
  });
  document.addEventListener("focusout", (e) => {
    const el = tipTarget(e);
    if (el) hideTooltip(el);
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") hideTooltip();
  });
  // Scrolling repositions the tooltip on its target
  // instead of hiding it: keyboard focus scrolls the
  // target into view and must keep its tooltip.
  function repositionTooltip() {
    if (!tooltipTarget) return;
    const rect = tooltipTarget.getBoundingClientRect();
    if (rect.bottom < 0 || rect.top > window.innerHeight) hideTooltip();
    else showTooltip(tooltipTarget);
  }
  window.addEventListener("scroll", repositionTooltip, { passive: true });
  window.addEventListener("resize", repositionTooltip);

  // Preparation pins: tap (mobile) toggles the percentage
  // tooltip; a tap on the pin inside a link chip shows the
  // tooltip instead of navigating.
  document.addEventListener("click", (e) => {
    const pin = e.target.closest(".prep-pin");
    document.querySelectorAll(".prep-pin.open").forEach((p) => {
      if (p !== pin) p.classList.remove("open");
    });
    if (pin) {
      const opening = !pin.classList.contains("open");
      pin.classList.toggle("open");
      if (opening) showTooltip(pin);
      else hideTooltip(pin);
      e.preventDefault();
    } else {
      hideTooltip();
    }
  });

  // Range inputs mirror their value into the output that
  // follows them, in the format the template names. The
  // fill variable mirrors the Basecoat range script, so
  // the track stays correct after a swap.
  function syncRange(input) {
    const min = parseFloat(input.min || "0");
    const max = parseFloat(input.max || "100");
    const value = parseFloat(input.value || "0");
    const pct = max === min ? 0 : ((value - min) / (max - min)) * 100;
    input.style.setProperty("--slider-value", `${pct}%`);
    const out = input.nextElementSibling;
    if (out && out.tagName === "OUTPUT" && input.dataset.output) {
      out.textContent = input.dataset.output.replace("{}", input.value);
    }
  }
  document.addEventListener("input", (e) => {
    if (e.target.matches('input[type="range"]')) syncRange(e.target);
  });

  // A morph swap keeps the nodes, but an open details the
  // server renders closed loses its state. Record the
  // open ones by position and restore them after.
  let openDetails = [];
  document.addEventListener("htmx:before:swap", () => {
    openDetails = [...document.querySelectorAll("details")].flatMap((d, i) =>
      d.open ? [i] : [],
    );
  });
  document.addEventListener("htmx:after:swap", (e) => {
    const all = document.querySelectorAll("details");
    for (const i of openDetails) {
      if (all[i]) all[i].open = true;
    }
    // A morph swap keeps dirty control values: a submitted
    // fresh form (mock rating, manual log, check-in) must
    // start from the server-rendered defaults, so the new
    // piece never inherits the previous slider or note.
    const source = e.detail?.ctx?.sourceElement;
    const fresh = source?.closest?.("form[data-fresh]")?.dataset.fresh;
    if (fresh) {
      document
        .querySelectorAll(`form[data-fresh="${fresh}"] [data-fresh-control]`)
        .forEach((input) => {
          input.value = input.defaultValue;
        });
    }
    document.querySelectorAll('input[type="range"]').forEach((input) => {
      syncRange(input);
    });
    hideTooltip();
    const main = document.getElementById("main");
    if (main?.dataset.title) document.title = main.dataset.title;
    init();
  });

  document.querySelectorAll('input[type="range"]').forEach((input) => {
    syncRange(input);
  });
  window.addEventListener("load", fitTileLabels);
  if (document.fonts?.ready) document.fonts.ready.then(fitTileLabels);
  let fitTimer;
  window.addEventListener("resize", () => {
    clearTimeout(fitTimer);
    fitTimer = setTimeout(fitTileLabels, 150);
  });
  init();
})();
