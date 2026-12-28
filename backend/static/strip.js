// Study strip: scroll fades, prev/next buttons, and
// mouse drag scrolling. Touch scrolling stays native.
(() => {
  function initStrip(wrap) {
    if (wrap.dataset.stripInit) return;
    const strip = wrap.querySelector(".strip");
    if (!strip) return;
    wrap.dataset.stripInit = "1";
    // The fade and the next button show while more cards
    // remain to the right; the previous button shows once
    // the strip is scrolled.
    function syncFade() {
      const more = strip.scrollWidth - strip.scrollLeft - strip.clientWidth > 4;
      wrap.classList.toggle("has-more", more);
      wrap.classList.toggle("has-prev", strip.scrollLeft > 4);
    }
    strip.addEventListener("scroll", syncFade, { passive: true });
    window.addEventListener("resize", syncFade);
    syncFade();
    // The buttons move the strip by one visible width.
    // The scroll is smooth, instant under reduced motion.
    const reduceMotion = window.matchMedia(
      "(prefers-reduced-motion: reduce)",
    ).matches;
    function step(dir) {
      const left = strip.scrollLeft + dir * strip.clientWidth;
      if (reduceMotion) {
        strip.scrollLeft = left;
      } else {
        strip.scrollTo({ left, behavior: "smooth" });
      }
    }
    wrap
      .querySelector(".strip-prev")
      ?.addEventListener("click", () => step(-1));
    wrap.querySelector(".strip-next")?.addEventListener("click", () => step(1));
    // Mouse drag: pointer events act only for the mouse.
    // A drag past 6px swallows the click that follows
    // it, so a drag never opens a card.
    let startX = 0;
    let startScroll = 0;
    let dragging = false;
    let moved = false;
    strip.addEventListener("pointerdown", (e) => {
      if (e.pointerType !== "mouse" || e.button !== 0) return;
      dragging = true;
      moved = false;
      startX = e.clientX;
      startScroll = strip.scrollLeft;
    });
    strip.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      const dx = e.clientX - startX;
      if (!moved && Math.abs(dx) > 6) {
        moved = true;
        strip.classList.add("dragging");
      }
      if (moved) strip.scrollLeft = startScroll - dx;
    });
    function endDrag() {
      dragging = false;
      strip.classList.remove("dragging");
    }
    strip.addEventListener("pointerup", endDrag);
    strip.addEventListener("pointercancel", endDrag);
    window.addEventListener("pointerup", endDrag);
    strip.addEventListener(
      "click",
      (e) => {
        if (moved) {
          e.preventDefault();
          e.stopPropagation();
          moved = false;
        }
      },
      true,
    );
  }
  function init() {
    document.querySelectorAll(".strip-wrap").forEach(initStrip);
  }
  document.addEventListener("htmx:after:swap", init);
  init();
})();
