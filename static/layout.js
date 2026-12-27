// Layout behaviour on every page: reveal-on-scroll for
// the budget bars, preparation tile label fitting,
// preparation pin tooltips, and range output labels.
// Re-initialises after an htmx swap.
(() => {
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

  // Preparation pins: tap (mobile) toggles the percentage
  // tooltip; a tap on the pin inside a link chip shows the
  // tooltip instead of navigating.
  document.addEventListener("click", (e) => {
    const pin = e.target.closest(".prep-pin");
    document.querySelectorAll(".prep-pin.open").forEach((p) => {
      if (p !== pin) p.classList.remove("open");
    });
    if (pin) {
      pin.classList.toggle("open");
      e.preventDefault();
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
  document.addEventListener("htmx:beforeSwap", () => {
    openDetails = [...document.querySelectorAll("details")].flatMap((d, i) =>
      d.open ? [i] : [],
    );
  });
  document.addEventListener("htmx:afterSwap", () => {
    const all = document.querySelectorAll("details");
    for (const i of openDetails) {
      if (all[i]) all[i].open = true;
    }
    document.querySelectorAll('input[type="range"]').forEach((input) => {
      syncRange(input);
    });
    const main = document.getElementById("main");
    if (main?.dataset.title) document.title = main.dataset.title;
    init();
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
