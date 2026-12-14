# Feature Specification: Ranked "Cosa studiare oggi" Strip and Collapsed Plan Generator (Striscia ordinata "Cosa studiare oggi" e generatore di piano chiuso)

**Feature Branch**: `feat/study-strip-013-spec`

**Created**: 2026-12-05

**Status**: Complete

**Input**: User description: «1. rinomina Cosa studi oggi? in
Genera piano di studio 2. rendilo collapsed come Registra una
sessione a mano (e mettili nella stessa sezione) 3. aggiungiamo
sopra a quella sezione una nuova "Cosa studiare oggi" (senza ?) in
cui c'è una lista di card Pezzo a scorrimento orizzontale di pezzi
in ordine di punteggio (dal più urgente al meno, includendoli tutti
quelli da preparare per i concorsi a cui si è iscritti)».

## Clarifications

### Session 2026-12-05

- "Cosa studi oggi?" is the heading `today.what`, used
  only in `templates/today.html:11`, in the branch of the
  home page that renders when no availability exists yet.
  When availability exists, the same form already sits
  inside a collapsed `<details>` ("Aggiungi una fascia").
- The collapse mechanism is the native `<details>`
  element. The manual log ("Registra una sessione a
  mano") already uses it, in its own panel below.
- The score needs no availability. `build_plan(today)`
  (`src/handlers.rs:758`) takes only the date: it scores
  every piece with the formula of cycle 005, groups
  choice pools, and returns the items sorted by score
  (`sort_plan_items`). Availability only sizes the plan
  later (`fill_today_plan`, top 8 through
  `allocate_minutes`).
- The strip population is the `build_plan` item list:
  every piece with at least one enrolled, future
  audition (`upcoming_auditions`, `src/handlers.rs:410`),
  one item per segment scope, one item per choice pool.
  Pieces skipped today are excluded by `build_plan`
  itself. This is not the baseline population: the
  baseline counts pieces with any future link, enrolled
  or not (`has_active`, `src/db.rs:714`), which is why
  the home page says 35 pieces while the two enrolled
  auditions link 30 distinct pieces (Santa Cecilia 20,
  San Carlo 15, 30 distinct across both, seed
  verified).
- The plan itself still renders only when the baseline
  is complete, availability exists, and the budget is
  above zero (`fill_today_plan`, `src/handlers.rs:1154`).
  The strip does not wait for any of the three: it is a
  ranking preview, and `build_plan` runs without them.
- A pool card in the strip is one card for the whole
  pool, as in the plan: the members are listed, the
  "A scelta" badge stays, and the card never suggests
  practicing every member.
- The plan cards carry a rank bar (`.plan-rank`), which
  is a decorative gradient strip, not a number. The
  strip cards show no rank number; the order and the
  score value carry the ranking.
- No test asserts the text "Cosa studi oggi?" or the
  current panel layout. The home page test asserts the
  baseline section appears while the baseline is open.

## Hypothesis Challenge

- The strip duplicates the plan when the plan exists:
  the plan already shows the top 8 items in score
  order. The strip adds two things the plan does not
  have: every scored item, not the top 8, and visibility
  before availability and before the baseline is
  complete. The alternative, to extend the plan to all
  items, is rejected: the plan is a time-boxed work
  list sized on the budget, while the strip is a
  ranking. The two keep separate roles.
- Collapsing the generator when no availability exists
  hides the primary action of an empty home page behind
  one tap. The owner asked for it explicitly, and the
  strip above it now carries the "what", so the cost is
  one tap on the action that follows the reading. If
  the collapsed generator proves annoying in use, the
  fix is to reopen it by default, not to rebuild the
  section.
- A pool card could instead list one card per member
  piece, since the owner said "card Pezzo". That would
  mislead: the plan asks for one member only, and the
  pool score is one score for the whole pool. One card
  per plan item keeps the strip and the plan in
  agreement.
- Showing the numeric score on each card could be
  noise. The order alone ranks the pieces. The score
  stays because it explains the order in the same
  format the plan cards already use ("Perché oggi?
  punteggio X"), and the strip has no "why" details
  element to carry it.
- The strip shows pieces already practiced today,
  with no marker. The order carries the effect: a
  session today resets the recency factor to its
  minimum (`recency = 1 + min(since / 7, cap)`,
  `src/score.rs`), so the piece ranks lower than
  before the session, and a higher confidence lowers
  the need factor too. One edge of the existing
  formula: a piece practiced yesterday as well
  carries the rest penalty this morning (`rest =
0.5`), which today's session lifts, so its drop
  lands tomorrow instead of today. This cycle does
  not change the formula; it records the edge.

## Functional Requirements

- FR-1: The home page heading "Cosa studi oggi?"
  becomes "Genera piano di studio". A new locale key
  `today.generate_plan` carries the text in all 6
  locales. The key `today.what` is retired from all 6
  locales.
- FR-2: In the branch with no availability, the
  availability form sits inside a collapsed
  `<details>` titled "Genera piano di studio", in the
  same panel as the manual log `<details>`
  ("Registra una sessione a mano"). Neither details
  carries the `open` attribute.
- FR-3: In the branch with availability, the manual
  log `<details>` moves into the availability panel,
  after the add-window `<details>`. The standalone
  manual log panel is removed. The windows list and
  the add-window details are unchanged.
- FR-4: A new section "Cosa studiare oggi" (new key
  `today.study_today`, no question mark) sits directly
  after the readiness section, in both branches, above
  the generator and manual log panel.
- FR-5: The strip lists the `build_plan(today)` items
  in their returned order, untruncated, with no
  minutes. Every scored item appears: single pieces,
  segment scopes, and one card per choice pool.
  Pieces skipped today do not appear.
- FR-6: Each strip card is compact: the piece title
  (composer, work, movement), the kind badge, the
  audition chips with preparation pins, the score
  value in the plan format, and a link to the piece
  diary page. Pool cards list every member and keep
  the "A scelta" badge. No timer, no form, no
  suggested minutes.
- FR-7: The strip renders regardless of baseline
  state and availability: with no availability, with
  an open baseline, and with the full plan below.
- FR-8: The strip scrolls horizontally with CSS
  only (`overflow-x: auto`, fixed-width cards, no
  JavaScript). The card styling reuses the existing
  card rules with one modifier class.
- FR-9: The preparation levels of the strip items are
  stamped with the same helper as the plan items, so
  the pins show the same values as the plan cards.
- FR-10: The new locale keys exist in all 6 locales.
  No locale key is left without a value in any locale.

## Success Criteria

- SC-1: On the live home page, the strip order equals
  the `build_plan` order for the same day, verified
  against the plan cards when the plan renders.
- SC-2: The strip item count equals the `build_plan`
  item count for the same day (no top-8 truncation,
  no skipped piece).
- SC-3: The heading reads "Genera piano di studio"
  and the section reads "Cosa studiare oggi", in
  Italian, with no question mark on the section.
- SC-4: Both the generator and the manual log are
  collapsed on load, in both branches, and sit in one
  panel.
- SC-5: The strip renders with no availability set
  and with the baseline open.
- SC-6: The strip cards show the same preparation
  pins as the plan cards for the same pieces.
- SC-7: A piece untouched for two days or more,
  practiced today, ranks lower in the strip than
  before the session.

## Decisions

- D-1: One card per plan item, not one card per pool
  member. The strip and the plan agree on what "one
  thing to study" means.
- D-2: The score value shows on each strip card, in
  the plan format. The order ranks; the number
  explains the order.
- D-3: The strip renders in every home state. It is
  a preview, not a step of the plan flow.
- D-4: The strip reuses `build_plan`. No new scoring
  logic, no new ranking, no change to the plan
  allocation.
- D-5: The scroll is CSS only. No JavaScript, no
  scroll buttons, no snap state to maintain.
- D-6: The heading rename uses a new locale key and
  retires `today.what`, instead of reusing a key
  whose name no longer describes its text.
- D-7: Practiced pieces carry no marker. The rank
  carries the effect: a session today resets the
  recency factor to its minimum, so the piece ranks
  lower than before the session. Whether a piece was
  studied today is irrelevant to its display; only
  its score matters. Edge: a piece practiced
  yesterday too lifts its rest penalty today, so its
  drop lands tomorrow.

## Questions

- Q-1: Confirm the unification of FR-3: in the branch
  with availability, the manual log moves into the
  availability panel. Alternative: leave that branch
  as it is, and unify only the branch with no
  availability.
- Q-2: Confirm one card per pool (D-1), not one card
  per member piece.
- Q-3: Confirm the numeric score on each strip card
  (D-2).
- Q-4: Confirm the strip renders during the open
  baseline (D-3), before the plan exists.
- Q-5: Answered by the owner at ratification: no
  done badge on practiced pieces. The rank drop is
  the signal; the list is every piece of the enrolled
  auditions, and nothing else.

## Assumptions

- A-1: The enrolled auditions are Santa Cecilia and
  San Carlo. La Fenice stays out until the owner
  enrolls.
- A-2: No change to the score formula, the plan
  allocation, the baseline gate, or the session
  logging. The strip reads; it does not act.
- A-3: The strip cards link to the piece diary page,
  as the plan cards do. Studying still happens from
  the plan cards or from the diary.
- A-4: The strip needs no minutes and no budget, so
  it never triggers the auto-skip rule.
