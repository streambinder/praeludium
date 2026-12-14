# Implementation Plan: Ranked "Cosa studiare oggi" Strip and Collapsed Plan Generator

**Feature Branch**: `feat/study-strip-013-spec`

**Created**: 2026-12-05

**Status**: Draft

## Phase 1: Strip data, home layout, styles, locales

- Add a `ranked` field to `TodayData`
  (`src/handlers.rs`): the full `build_plan(today)`
  item list, in returned order, untruncated.
- Compute the list in `handle_today`, after
  `fill_today_plan`, so the strip is independent of
  the baseline gate, the availability, and the budget.
  `fill_today_plan` keeps its own `build_plan` call;
  the extra call is one more read of the local
  database per home load.
- Stamp the preparation levels of the strip items
  with the same helper as the plan items
  (`stamp_today_levels`), so the pins match the plan
  cards.
- Restructure `templates/today.html`:
  - New section after the readiness partial, in both
    branches, with the heading `today.study_today`
    and a horizontal strip of compact cards, one per
    ranked item. Pool items render as one card with
    every member and the "A scelta" badge.
    Practiced items carry no marker; their lower
    rank comes from the score.
  - Branch with no availability: the availability
    form moves into a collapsed `<details>` titled
    with `today.generate_plan`, in the same panel as
    the manual log `<details>`.
  - Branch with availability: the manual log
    `<details>` moves into the availability panel,
    after the add-window `<details>`; the standalone
    manual log panel is removed.
- Add the strip styles to `static/style.css`: one
  modifier class on the row (`overflow-x: auto`,
  fixed-width cards) reusing the card rules. No
  JavaScript.
- Add the keys `today.generate_plan` and
  `today.study_today` to all 6 locales. Retire
  `today.what` from all 6 locales. Italian texts:
  "Genera piano di studio" and "Cosa studiare oggi".

## Phase 2: Tests

- Integration test (`tests/routes.rs`): with a
  seeded audition, pieces, baselines, and
  availability, the home page contains the strip in
  `build_plan` order, with the same item count, and
  the plan cards below agree on the first items.
- Integration test: with no availability and an
  open baseline, the home page contains the strip
  and the collapsed "Genera piano di studio"
  details, and no plan section.
- Integration test: the generator and manual log
  details carry no `open` attribute, and sit in one
  panel, in both branches.
- Unit test (`src/handlers.rs`, if the ranking needs
  one): the ranked list equals the `build_plan`
  output for the same day.
- Run the full gate: `cargo fmt --all`, `cargo
clippy --all-targets -- -D warnings`, `cargo test
--all-targets`, coverage with the exact CI command
  `cargo llvm-cov --locked --fail-under-lines 90`,
  and `prettier --check` on the changed locales and
  CSS. Prettier does not run on the templates: its
  parser fails on the minijinja tags.

## Phase 3: Deploy and verify

- No data step, no migration, no seed change. The
  backup of the live database runs before the merge,
  as in every cycle.
- Merge the implementation PR with rebase, watch the
  master run (lint, rust, Docker, deploy), then
  verify live against SC-1 to SC-7: strip order
  against the plan cards, strip count against
  `build_plan`, headings in Italian, both details
  collapsed in one panel, strip present with no
  availability, pins matching the plan cards, and a
  practiced piece ranking lower than before its
  session.

## Commit plan

- One commit for the implementation, as in cycle
  012: the code phase touches `src/handlers.rs` and
  the test phase touches the same file for the
  colocated unit tests, so two commits would break
  the rule that each file appears in exactly one
  commit. The spec PR holds one commit.
