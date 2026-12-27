// Auditions priority list: drag the handle to reorder the
// upcoming auditions. Mouse drags use native HTML5 dragging
// with its ghost; touch and pen use pointer events. Either
// way the cards underneath shift aside with a FLIP
// transition to open the drop slot, and the new order posts
// to the server, which derives the priority weights from
// the positions. Arrow keys on a focused handle move its
// card with the same animation. There is no no-JavaScript
// reorder fallback, by owner choice.
(() => {
  function cardsOf(list) {
    return [...list.querySelectorAll("[data-audition-id]")];
  }

  function orderOf(list) {
    return cardsOf(list)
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
    let drag = null;

    // Record the layout at drag start; sibling shifts are
    // transforms against these rects, so the list itself
    // never reflows while dragging.
    function begin(card) {
      const cards = cardsOf(list);
      const rects = cards.map((c) => c.getBoundingClientRect());
      const index = cards.indexOf(card);
      const gap =
        index + 1 < cards.length
          ? rects[index + 1].top - rects[index].bottom
          : index > 0
            ? rects[index].top - rects[index - 1].bottom
            : 0;
      drag = {
        card,
        cards,
        rects,
        start: index,
        target: index,
        slot: rects[index].height + gap,
        dropped: false,
      };
      card.classList.add("dragging");
      list.classList.add("sorting");
    }

    function targetFromY(y) {
      let target = 0;
      drag.cards.forEach((card, index) => {
        if (card === drag.card) return;
        const rect = drag.rects[index];
        if (y > rect.top + rect.height / 2) target += 1;
      });
      return target;
    }

    // Shift the cards between the start and target slots by
    // one slot, opening the drop space underneath.
    function shift(target) {
      drag.target = target;
      drag.cards.forEach((card, index) => {
        if (card === drag.card) return;
        let dy = 0;
        if (drag.start < target && index > drag.start && index <= target) {
          dy = -drag.slot;
        } else if (
          target < drag.start &&
          index >= target &&
          index < drag.start
        ) {
          dy = drag.slot;
        }
        card.style.transform = dy ? `translateY(${dy}px)` : "";
      });
    }

    function clearTransforms() {
      for (const card of cardsOf(list)) card.style.transform = "";
      list.classList.remove("sorting");
    }

    function finish(commit) {
      if (!drag) return;
      const { card, cards, start, target } = drag;
      drag = null;
      card.classList.remove("dragging");
      card.draggable = false;
      clearTransforms();
      if (!commit || target === start) return;
      const siblings = cards.filter((c) => c !== card);
      if (target < siblings.length) list.insertBefore(card, siblings[target]);
      else list.appendChild(card);
      postOrder(list);
    }

    // Native HTML5 dragging for the mouse: the handle arms
    // draggable on the card, so links and text stay usable.
    list.addEventListener("mousedown", (e) => {
      const handle = e.target.closest("[data-drag-handle]");
      if (!handle) return;
      const card = handle.closest("[data-audition-id]");
      if (card) card.draggable = true;
    });
    list.addEventListener("dragstart", (e) => {
      const card = e.target.closest("[data-audition-id]");
      if (!card) return;
      begin(card);
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", card.dataset.auditionId);
    });
    list.addEventListener("dragover", (e) => {
      if (!drag) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      shift(targetFromY(e.clientY));
    });
    list.addEventListener("drop", (e) => {
      if (!drag) return;
      e.preventDefault();
      drag.dropped = true;
      finish(true);
    });
    list.addEventListener("dragend", () => {
      if (drag && !drag.dropped) finish(false);
    });

    // Pointer dragging for touch and pen, where HTML5 drag
    // does not run: the card follows the finger while the
    // same shift animation opens the slot.
    let pointer = null;
    list.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse") return;
      const handle = e.target.closest("[data-drag-handle]");
      if (!handle) return;
      const card = handle.closest("[data-audition-id]");
      if (!card) return;
      pointer = { id: e.pointerId, startY: e.clientY, moved: false };
      begin(card);
      handle.setPointerCapture(e.pointerId);
      e.preventDefault();
    });
    list.addEventListener("pointermove", (e) => {
      if (!pointer || !drag || e.pointerId !== pointer.id) return;
      const dy = e.clientY - pointer.startY;
      if (!pointer.moved && Math.abs(dy) < 6) return;
      pointer.moved = true;
      drag.card.style.transform = `translateY(${dy}px)`;
      shift(targetFromY(e.clientY));
    });
    function endPointer(e) {
      if (!pointer || e.pointerId !== pointer.id) return;
      const moved = pointer.moved;
      pointer = null;
      finish(moved);
    }
    list.addEventListener("pointerup", endPointer);
    list.addEventListener("pointercancel", endPointer);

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
      // FLIP: swap, invert both cards to their old spots,
      // then release so they glide past each other.
      const before = new Map(
        cardsOf(list).map((c) => [c, c.getBoundingClientRect().top]),
      );
      if (e.key === "ArrowUp") list.insertBefore(card, sibling);
      else list.insertBefore(sibling, card);
      for (const c of [card, sibling]) {
        const dy = before.get(c) - c.getBoundingClientRect().top;
        c.style.transition = "none";
        c.style.transform = `translateY(${dy}px)`;
      }
      requestAnimationFrame(() => {
        for (const c of [card, sibling]) {
          c.style.transition = "";
          c.style.transform = "";
        }
      });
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
