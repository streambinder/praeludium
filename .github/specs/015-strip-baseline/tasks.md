# Tasks: Strip Fade and Swipe, Baseline Population

**Feature Branch**: `feat/strip-baseline-015`

**Created**: 2026-12-17

**Status**: Draft

## Phase 1: Strip markup, styles, script, baseline filter

- [x] T001 Wrap the strip row in a `strip-wrap` div in
      `templates/strip_partial.html`
- [x] T002 Add the fade overlay and the hidden scrollbar to
      `static/style.css` (3rem band, gradient to `var(--bg)`,
      `pointer-events: none`, `has-more` class, no transition
      under `prefers-reduced-motion`)
- [x] T003 Add the strip script to `templates/strip_partial.html`
      (fade state on scroll, resize, and load; mouse-only drag
      with a 6px threshold and click suppression; touch stays
      native; no smooth scrolling)
- [x] T004 Filter the baseline to enrolled, future-dated links
      in `fill_baseline` (`src/handlers.rs`)
- [x] T005 Filter the baseline by valued cluster in
      `fill_baseline` (conservative rule, Q-1; no-valuation
      clusters show every member). `list_pieces` and `has_active`
      unchanged.

## Phase 2: Tests

- [x] T006 Unit test in `src/handlers.rs`: enrolled-only,
      cluster exclusion, mandatory-elsewhere kept, no-valuation
      cluster shows every member
- [x] T007 Integration test in `tests/routes.rs`: La
      Fenice-only piece and valued-cluster sibling absent from the
      baseline section
- [x] T008 Integration test in `tests/routes.rs`: strip markup
      carries the `strip-wrap` wrapper; strip order and count match
      `build_plan`
- [x] T009 Full gate green: fmt, clippy, test, coverage with
      the exact CI command, prettier on the changed CSS

## Phase 3: Deploy and verify

- [x] T010 Backup of the live database before the merge
- [x] T011 Merge the implementation PR with rebase and watch
      the master run green
- [x] T012 Live verification of SC-1 to SC-5 on the home page
- [x] T013 Close the cycle: spec status to Complete, converge PR
