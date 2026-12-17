# Feature Specification: Strip Fade and Swipe, Baseline Population (Sfumatura e scorrimento della striscia, popolazione della baseline)

**Feature Branch**: `feat/strip-baseline-015-spec`

**Created**: 2026-12-17

**Status**: Draft

**Ratified**: 2026-12-17 (Q-1 conservative, Q-2 right edge only)

**Input**: User description: «1. invece della sliding bar orizzontale nella sezione dei pezzi da studiare in homepage, fai ombreggiatura sulla destra se ci sono ancora card da girare e permetti all'utente di swipare scorrendo direttamente col dito/mouse da destra verso sinistra e viceversa» and «3. non dovrebbero comparire pezzi su cui fare una prima valutazione se non fanno parte di almeno un concorso a cui si è iscritti / se fanno parte di un cluster per cui abbiamo già valutazioni a riguardo per un altro pezzo nello stesso cluster».

## Clarifications

### Session 2026-12-17

- The strip is the "Cosa studiare oggi" section of the home page
  (`templates/strip_partial.html`, cycle 013). It lists the
  `build_plan(today)` items in score order, one compact card per
  item, one card per choice pool.
- The strip scrolls today with CSS only (`static/style.css`,
  `.strip`: `overflow-x: auto`, `scrollbar-width: thin`,
  fixed-width cards of 17rem). Cycle 013 decided this
  explicitly (D-5: no JavaScript, no scroll buttons). The
  screenshot of 2026-12-17 shows the thin scrollbar under the
  cards. There is no script attached to the strip.
- The page background behind the strip is `var(--bg)` (`#f6f3ec`)
  with two faint radial gradients (`static/style.css`, `body`).
  At the strip's height the background reads as the flat base
  color.
- The baseline is the "Da dove parti?" section of the home page
  (`templates/today.html`, `#baseline`). It asks for a first
  confidence declaration (0 = never touched, 5 = secure) per
  piece. A declaration is stored as a zero-minute session with
  `note='baseline'` (`handle_set_baseline`,
  `src/handlers.rs:1789`).
- The baseline population today is `fill_baseline`
  (`src/handlers.rs:1402`): a piece appears when `has_active`
  is true and it is not valued. `has_active` means any
  future-dated link, enrolled or not (`src/db.rs:714`).
  Valued means the piece id is in `valued_piece_ids`
  (`src/handlers.rs:257`): any session with minutes above zero,
  confidence above zero, or note `baseline`.
- The plan renders only when the baseline is empty
  (`fill_today_plan`, `src/handlers.rs:1158`): the baseline
  population is the gate of the plan.
- A choice cluster is a named group on the link
  (`piece_audition.cluster`), keyed by (audition, cluster)
  (`src/db.rs:83`). Cycle 012 counts each cluster once, at its
  best-prepared member, for readiness. A pool item scores its
  confidence from the union of the member sessions: the most
  recent valued session of any member rates the whole pool
  (`score_pool`, `src/handlers.rs:665`). A pool needs two or
  more eligible members (`plan_pools`, `src/handlers.rs:618`);
  members that fail eligibility keep their normal single items.
- The enrolled auditions are Santa Cecilia and San Carlo. La
  Fenice is not enrolled. The Piatti caprices nn. 3, 6, 10, 12
  are distinct pieces in the `piatti` cluster of Santa Cecilia
  (cycle 012); the diary holds valuations for n. 6 and n. 10.
- Live state observed in the screenshots of 2026-12-17: the
  baseline reads 26 of 30 declared, and the four undeclared
  cards are Mozart Sinfonia n. 40 I mov. and IV mov. (La
  Fenice, not enrolled) and Piatti Capriccio n. 12 and n. 3
  (Santa Cecilia, `piatti` cluster). Both pairs fall under the
  new rule. The exact live counts are verified at deploy, not
  assumed here.
- The imperium basic-auth change for the control user is not
  part of this cycle. It ships as a separate change in the
  imperium repository.

## Hypothesis Challenge

- The scrollbar is the standard affordance for a scrollable
  row. Removing it hides the scrollability from a user who
  never tries to swipe. The fade replaces it as the affordance,
  and it is visible exactly while more cards remain. If the
  fade proves too subtle in use, the fix is a stronger fade,
  not a return of the scrollbar: the owner asked for the
  scrollbar to go.
- Touch swipe already works: native overflow scrolling handles
  finger drags. Mouse drag does not exist today: a mouse user
  scrolls with the wheel or the scrollbar. The drag needs a
  small script (pointer events) and must not break the card
  links: a drag past a small threshold suppresses the click
  that follows it, a plain click still opens the diary. The
  alternative, wheel-only scrolling for the mouse, is
  rejected: the owner asked for mouse drag explicitly.
- Baseline, enrolled-only: a piece linked only to auditions
  the user never enrolled in cannot enter the plan
  (`build_plan` scores enrolled upcoming auditions only), so
  its confidence is never read. Asking for it wastes a
  declaration and holds the plan gate closed. Dropping it
  loses nothing. Edge: if the user enrolls in that audition
  later, its unvalued pieces re-enter the baseline then, and
  the gate closes again until they are declared. That is the
  correct behavior, not a regression.
- Baseline, one valuation per cluster: the pool item already
  reads the union of the member sessions, so one valued
  member rates the whole cluster for scoring. Asking for a
  first assessment of every sibling repeats a valuation the
  plan never reads separately. When no member of a cluster is
  valued yet, every member still appears: the exclusion
  triggers only when another member already carries a
  valuation. A piece that is a pool member in one audition and
  mandatory in another still needs its own valuation for the
  mandatory item, so the exclusion is conservative: it applies
  only when every enrolled link of the piece sits inside a
  valued cluster (Q-1, ratified 2026-12-17).
- Showing every cluster member until the first valuation is
  the literal rule: the exclusion triggers only when another
  member is already valued. Showing one representative per
  cluster from the start would hide pieces the user may want
  to declare first, and the owner did not ask for it.

## Functional Requirements

- FR-1: The strip shows no scrollbar in any browser
  (`scrollbar-width: none` and the WebKit rule).
- FR-2: A fade overlays the right edge of the strip while more
  cards remain to the right. The fade is hidden when the strip
  is scrolled to the end, and hidden when all cards fit with no
  overflow. The fade never covers a card link: it ignores
  pointer input.
- FR-3: The strip scrolls by finger drag (native), by mouse
  drag (pointer drag moves the row), by wheel and trackpad, and
  by keyboard when the row has focus. A mouse drag past a
  small movement threshold does not open a card; a plain click
  on a card still opens its diary page.
- FR-4: The strip content is unchanged: the `build_plan`
  order, the full item count, one card per pool, the score
  value, and the diary links.
- FR-5: A piece appears in the baseline only when it has at
  least one enrolled, future-dated audition link.
- FR-6: A piece does not appear in the baseline when every
  enrolled, future-dated link of the piece sits inside an
  enrolled (audition, cluster) pair for which another member
  piece is valued. A link without a cluster never sits inside
  a valued cluster. When no member of a cluster is valued,
  every member of the cluster appears in the baseline.
- FR-7: The baseline counts (`BaselineTotal`, `BaselineDone`)
  follow the same population as the baseline cards, and the
  plan gate follows the new population: the plan renders once
  the reduced baseline is complete.
- FR-8: No change to the score formula, the plan allocation,
  the baseline declaration endpoint, session logging, or the
  strip ranking.
- FR-9: The change introduces no smooth-scroll animation. The
  fade appears and disappears without motion-dependent
  behavior, under the existing reduced-motion rules.
- FR-10: The home page tests cover the new population (the
  `baseline_split_and_skipped_sort` unit test and the routes
  integration tests) and the strip markup (fade wrapper
  present, scrollbar hidden by style).

## Success Criteria

- SC-1: On the live home page, no scrollbar shows under the
  strip. The right-edge fade is visible while cards remain,
  and gone at the end of the row and when all cards fit.
- SC-2: On the live home page, a mouse drag scrolls the strip
  left and right, a finger swipe scrolls it, and a plain click
  on a card still opens the piece diary page.
- SC-3: On the live home page, the two La Fenice cards and the
  two Piatti cards of the 2026-12-17 screenshots no longer
  appear in the baseline. The baseline count drops to the
  enrolled-only, cluster-deduped population; the exact numbers
  are verified live at deploy.
- SC-4: On the live home page, the plan renders once the
  reduced baseline is complete.
- SC-5: The strip order and item count still equal the
  `build_plan` order and count for the same day.
- SC-6: The full gate is green: fmt, clippy, test, coverage
  with the exact CI command, prettier on locales and CSS.

## Decisions

- D-1: The fade is an overlay on a wrapper around the strip,
  shown and hidden from the scroll position by a small script.
  A static CSS mask is rejected: it would fade the right edge
  even at the end of the row.
- D-2: Mouse drag uses pointer events with a movement
  threshold and click suppression. Touch drag stays native.
  No scroll buttons, no snap.
- D-3: The scrollbar is removed entirely, not restyled. The
  fade is the affordance that replaces it.
- D-4: The baseline population rule lives in `fill_baseline`.
  `has_active` keeps its current meaning (any future link);
  the enrolled and cluster filters apply at the baseline, not
  in `list_pieces`.
- D-5: "Valued" reuses `valued_piece_ids` (minutes above zero,
  confidence above zero, or note `baseline`). A practice
  session counts as a valuation.
- D-6: A cluster is keyed by (audition, cluster). Only
  enrolled-audition clusters count toward the exclusion.
- D-7: This cycle revises cycle 013 D-5 (CSS-only scroll).
  The strip now needs a small script for the fade state and
  the mouse drag. Nothing else about 013 changes.
- D-8: The fade gradient ends at `var(--bg)` (`#f6f3ec`),
  the page background behind the strip.

## Questions

- Q-1: Answered by the owner at ratification (2026-12-17):
  conservative. A piece mandatory in another enrolled
  audition keeps its baseline card. The literal reading is
  rejected.
- Q-2: Answered by the original request: the fade sits on the
  right edge only, never on the left edge, even mid-scroll.
- Q-3: Open. The implementation proceeds with the fixed
  3rem band as the default; the width is adjustable in
  review.

## Assumptions

- A-1: The enrolled auditions are Santa Cecilia and San Carlo.
  La Fenice stays out until the owner enrolls.
- A-2: Piatti caprices n. 6 and n. 10 are valued. Verified
  live at implementation, not assumed for the deploy check.
- A-3: No change to the score formula, the plan allocation, the
  baseline gate mechanism, or the session logging. The strip
  reads; it does not act.
- A-4: This spec lives under `.github/specs/015-...`, stacked
  on the cycle 014 converge branch, and merges after cycle 014.
- A-5: The imperium basic-auth change is a separate change in
  the imperium repository, not part of this cycle.
