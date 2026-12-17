# Feature Specification: Strip Scroll Buttons and Card Drag Fix (Pulsanti di scorrimento della striscia e fix del trascinamento sulle card)

**Feature Branch**: `feat/strip-buttons-016`

**Created**: 2026-12-17

**Status**: Ratified 2026-12-17 (Q-1: one visible width; Q-2: smooth,
instant under `prefers-reduced-motion`)

**Input**: User description: «OK funziona, unica cosa è che se trascino una delle card, invece che uno degli spazi tra le card, mi trascina il link della card, quindi la lista non scorre. se invece trascino lo spazio tra le card funziona. aggiungi un pulsante < e > per andare a destra e sinistra se c'è ancora da andare a destra e sinistra.»

## Clarifications

### Session 2026-12-17

- The drag works in the gaps between cards but not on the cards
  (live report by the user, 2026-12-17, after the 015 deploy).
- The strip markup is `templates/strip_partial.html` (cycle 015):
  every card holds an `<a class="card-link">` to the piece diary
  page, pool cards hold one link per pool member.
- The 015 strip script handles pointer events for mouse drag
  (`pointerdown`, `pointermove`, `pointerup`, click suppression
  past 6px). It never cancels the native drag of the links.
- The right-edge fade from 015 stays: it shows while more cards
  remain and hides at the end of the row.
- The buttons are `<` and `>` as requested, overlaid on the strip
  edges, shown only while there is room to scroll in that
  direction, hidden when all cards fit.
- The site has six locales (`locales/de.json`, `en.json`, `es.json`,
  `fr.json`, `it.json`, `pt.json`). Button labels need locale keys.
- Cycle 015 is deployed but not converged: its SC-2 (a mouse drag
  scrolls the strip) is not met when the drag starts on a card.
  This cycle fixes that gap; 015 converges after this cycle is
  verified live.

## Hypothesis Challenge

- Hypothesis: the native drag of the card link hijacks the mouse
  drag. Evidence: (1) the user report: drag works in the gaps,
  where no link sits, and fails on the cards, where the link sits;
  (2) the code: the card links are plain `<a>` elements, draggable
  by default in browsers, and the 015 script has no
  `draggable="false"`, no `dragstart` handler, and no
  `setPointerCapture`; (3) the browser starts a native drag on
  mousedown plus move over a draggable element, and that drag takes
  over the gesture before the pointer handlers scroll anything.
- Alternatives considered: (a) the 6px drag threshold is too high
  — rejected: the same threshold scrolls fine from the gaps;
  (b) the capture-phase click handler blocks the drag — rejected:
  it acts only on the click after a drag, and on cards the drag
  never starts; (c) touch interference — rejected: the report is
  about the mouse, and touch scrolling stays native.
- Outcome: specify the fix as proposed (`draggable="false"` on the
  strip card links) plus the requested buttons. Fixing the drag
  alone does not satisfy the request: the user asked for the
  buttons explicitly.

## Functional Requirements

- FR-1: Dragging the strip with the mouse scrolls it when the drag
  starts on a card, the same as when it starts in a gap.
- FR-2: A plain click on a card still opens the piece diary page;
  a drag past 6px still swallows the click that follows it.
- FR-3: Touch swipe stays native (no change).
- FR-4: A `<` button sits at the left edge of the strip and a `>`
  button at the right edge, overlaid on the strip, vertically
  centered.
- FR-5: The `<` button shows only when the strip is scrolled right
  (room to the left); the `>` button shows only when more cards
  remain to the right; both hide when all cards fit.
- FR-6: Clicking a button scrolls the strip by one visible width
  (`strip.clientWidth`) in that direction.
- FR-7: The button scroll is smooth (`scrollTo` with
  `behavior: "smooth"`); instant under `prefers-reduced-motion`.
- FR-8: The buttons are real `<button>` elements with localized
  aria-labels (`today.strip_prev`, `today.strip_next`) in all six
  locales.
- FR-9: The right-edge fade behavior is unchanged.
- FR-10: No other page, plan, baseline, or endpoint changes.

## Success Criteria

- SC-1: On the live home page, a mouse drag starting on a card
  scrolls the strip left and right; drag in gaps still works;
  touch swipe still works; a plain click on a card still opens
  the diary.
- SC-2: On the live home page, the `<` button is visible only
  when scrolled right and the `>` button only while more cards
  remain; both hidden when all cards fit.
- SC-3: On the live home page, clicking `<` or `>` moves the strip
  in that direction.
- SC-4: The fade still shows while more cards remain and hides at
  the end of the row.
- SC-5: The full gate is green: fmt, clippy, test, coverage with
  the exact CI command, prettier on CSS and locales.
- SC-6: The 015 SC-2 gap is closed by this cycle; 015 converges
  after this cycle is verified live.

## Decisions

- D-1: The drag fix is `draggable="false"` on the strip card links
  (declarative, one mechanism). No `dragstart` listener is added.
- D-2: Buttons are overlaid inside `.strip-wrap` (absolute,
  vertically centered), not outside the strip (no layout change).
- D-3: Button visibility reuses the script's 4px threshold: the
  left button shows when `scrollLeft > 4`, the right button when
  `scrollWidth - scrollLeft - clientWidth > 4` (the same condition
  as the fade).
- D-4: Buttons are real `<button type="button">` elements
  (keyboard accessible, no extra handlers).
- D-5: Glyphs are `<` and `>` as requested (escaped in the
  template).

## Questions (ratified 2026-12-17)

- Q-1: Scroll amount per click — one visible width (ratified).
- Q-2: Button scroll smooth (ratified; instant under
  `prefers-reduced-motion`).

## Assumptions

- The strip still holds 17 cards; the count is unchanged by this
  cycle.
- The fade and the drag script from 015 stay in place; this cycle
  extends them.
- 015 converges after this cycle verifies live (its SC-2 gap is
  fixed here).
