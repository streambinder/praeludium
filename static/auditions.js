// Auditions priority list: drag the handle (mouse or
// touch) to reorder the upcoming auditions. The new
// order posts to the server, which derives the priority
// weights from the positions. Arrow keys on a focused
// handle move its card; the up/down buttons in the
// markup are the no-JavaScript fallback.
(() => {
  function orderOf(list) {
    return [...list.querySelectorAll("[data-audition-id]")]
      .map((card) => card.dataset.auditionId)
      .join(",");
  }

  function postOrder(list) {
    const order = orderOf(list);
    if (window.htmx) {
      window.htmx.ajax("POST", "/auditions/reorder", {
        target: "#main",
        swap: "innerMorph",
        values: { order },
      });
    } else {
      const form = document.createElement("form");
      form.method = "post";
      form.action = "/auditions/reorder";
      const input = document.createElement("input");
      input.type = "hidden";
      input.name = "order";
      input.value = order;
      form.appendChild(input);
      document.body.appendChild(form);
      form.submit();
    }
  }

  function initList(list) {
    if (list.dataset.sortableInit) return;
    list.dataset.sortableInit = "1";
    let dragging = null;
    let startY = 0;
    let moved = false;

    list.addEventListener("pointerdown", (e) => {
      const handle = e.target.closest("[data-drag-handle]");
      if (!handle) return;
      dragging = handle.closest("[data-audition-id]");
      if (!dragging) return;
      startY = e.clientY;
      moved = false;
      handle.setPointerCapture(e.pointerId);
      e.preventDefault();
    });

    list.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      if (!moved && Math.abs(e.clientY - startY) < 6) return;
      moved = true;
      dragging.classList.add("dragging");
      const siblings = [
        ...list.querySelectorAll("[data-audition-id]:not(.dragging)"),
      ];
      const after = siblings.find((card) => {
        const rect = card.getBoundingClientRect();
        return e.clientY < rect.top + rect.height / 2;
      });
      if (after) list.insertBefore(dragging, after);
      else list.appendChild(dragging);
    });

    function endDrag() {
      if (!dragging) return;
      const wasMoved = moved;
      dragging.classList.remove("dragging");
      dragging = null;
      moved = false;
      if (wasMoved) postOrder(list);
    }
    list.addEventListener("pointerup", endDrag);
    list.addEventListener("pointercancel", endDrag);

    list.addEventListener("keydown", (e) => {
      const handle = e.target.closest("[data-drag-handle]");
      if (!handle || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
      const card = handle.closest("[data-audition-id]");
      const sibling =
        e.key === "ArrowUp"
          ? card.previousElementSibling
          : card.nextElementSibling;
      if (!sibling?.dataset.auditionId) return;
      e.preventDefault();
      if (e.key === "ArrowUp") list.insertBefore(card, sibling);
      else list.insertBefore(sibling, card);
      handle.focus();
      postOrder(list);
    });
  }

  function init() {
    document.querySelectorAll("[data-sortable]").forEach(initList);
  }
  document.addEventListener("htmx:after:swap", init);
  init();
})();
