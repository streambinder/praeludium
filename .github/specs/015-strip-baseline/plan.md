# Implementation Plan: Strip Fade and Swipe, Baseline Population

**Feature Branch**: `feat/strip-baseline-015-spec`

**Created**: 2026-12-17

**Status**: Draft

## Phase 1: Strip markup, styles, script, baseline filter

- Wrap the strip row in a `strip-wrap` div in
  `templates/strip_partial.html`. The wrapper carries the
  fade overlay; the row keeps the cards.
- Add the strip styles to `static/style.css`:
  - `.strip` hides its scrollbar (`scrollbar-width: none`
    and the `::-webkit-scrollbar` rule).
  - `.strip-wrap` is positioned relative. Its `::after` is
    an absolute band, about 3rem wide, at the right edge,
    with a gradient from transparent to `var(--bg)`,
    `pointer-events: none`, and opacity 0 by default. The
    `has-more` class on the wrapper sets opacity 1. The
    opacity transition is disabled under
    `prefers-reduced-motion`.
- Add a small inline script to `templates/strip_partial.html`:
  - A state function toggles `has-more` on the wrapper when
    `scrollWidth - scrollLeft - clientWidth` exceeds a small
    threshold (a few pixels, for subpixel rounding). It runs
    on scroll, on resize, and once at load.
  - Mouse drag: on pointer down with a mouse pointer, record
    the start position and scroll offset; on pointer move,
    scroll the row by the drag distance. Touch pointers are
    left to the browser's native scrolling: the handler acts
    only for `pointerType === 'mouse'`. A drag past a small
    movement threshold (about 6px) suppresses the click that
    follows it, so a drag never opens a card; a plain click
    still opens the diary page.
  - No smooth scrolling is introduced; the drag sets
    `scrollLeft` directly.
- Change the baseline population in `fill_baseline`
  (`src/handlers.rs:1402`). `list_pieces` and `has_active`
  keep their current meaning; the filters apply at the
  baseline only:
  - A piece appears only when it has at least one enrolled,
    future-dated audition link. Only future links count, as
    in `has_active` and `upcoming_auditions`.
  - Build the set of valued (audition, cluster) keys from
    the pieces slice and the `valued` set: a key enters the
    set when a valued member piece holds that enrolled,
    future-dated, clustered link. A piece is excluded when
    every enrolled, future-dated link of the piece sits
    inside such a key. A link without a cluster never sits
    inside a valued cluster, so a piece with any unclustered
    enrolled link keeps its card. A valued piece is already
    excluded by the `valued` check, so building the set from
    all valued pieces is correct: the only piece a key could
    falsely trigger for is the valued piece itself.
  - The baseline order is unchanged (the `list_pieces`
    order: composer, work, movement). The counts and the plan
    gate follow the new population with no further change.
- No change to the score formula, the plan allocation, the
  baseline declaration endpoint, session logging, or the
  strip ranking. No locale change: no new text is introduced.

## Phase 2: Tests

- Unit test (`src/handlers.rs`, extend
  `baseline_split_and_skipped_sort` or add a sibling): a piece
  with only non-enrolled future links is excluded; a piece
  with an enrolled future link is kept; a piece whose every
  enrolled link sits in a valued cluster is excluded; a piece
  with one enrolled link in a valued cluster and one mandatory
  enrolled link elsewhere is kept; when no member of a cluster
  is valued, every member appears.
- Integration test (`tests/routes.rs`): with a seeded audition,
  pieces, baselines, and availability, a La Fenice-only piece
  is absent from the baseline section, and a Piatti sibling is
  absent once another member of the `piatti` cluster is valued.
- Integration test (`tests/routes.rs`): the home page strip
  markup carries the `strip-wrap` wrapper, and the strip order
  and count still match `build_plan`.
- Run the full gate: `cargo fmt --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo test --all-targets`,
  coverage with the exact CI command `cargo llvm-cov --locked
  --fail-under-lines 90`, and `prettier --check` on the changed
  CSS. Prettier does not run on the templates: its parser fails
  on the minijinja tags.

## Phase 3: Deploy and verify

- No data step, no migration, no seed change. The backup of
  the live database runs before the merge, as in every cycle.
- Merge the implementation PR with rebase, watch the master
  run (lint, rust, Docker, deploy), then verify live against
  SC-1 to SC-5: no scrollbar under the strip, fade visible
  while cards remain and gone at the end, mouse drag and finger
  swipe scroll the strip, plain clicks still open the diary,
  the two La Fenice cards and the two Piatti cards of the
  2026-12-17 screenshots are gone from the baseline, the plan
  renders once the reduced baseline is complete, and the strip
  order and count still equal `build_plan`.

## Commit plan

- One commit for the implementation, as in cycle 013: the code
  phase touches `src/handlers.rs` and the test phase touches
  the same file for the colocated unit tests, so two commits
  would break the rule that each file appears in exactly one
  commit. The spec PR holds one commit.
