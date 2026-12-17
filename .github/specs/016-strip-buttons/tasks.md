# Tasks: Strip Scroll Buttons and Card Drag Fix

**Feature Branch**: `feat/strip-buttons-016`

**Spec**: `.github/specs/016-strip-buttons/spec.md` (Status: Ratified 2026-12-17)

## Phase 1: Markup, styles, script, locales

- [x] T001 Add the `<` and `>` buttons to `strip_partial.html`
      inside `.strip-wrap` with localized aria-labels
- [x] T002 Add `draggable="false"` to the strip card links (pool
      and single-piece branches)
- [x] T003 Style the buttons in `static/style.css` (absolute,
      centered, circular, above the fade, hidden unless `has-prev` /
      `has-more`)
- [x] T004 Extend the strip script: `has-prev` toggle on scroll /
      resize / load, button click handlers with the ratified scroll
      amount and behavior
- [x] T005 Add `today.strip_prev` / `today.strip_next` to all six
      locale files

## Phase 2: Tests

- [x] T006 Integration test: buttons present with the locale
      aria-labels, card links carry `draggable="false"`
- [x] T007 Integration test: script contains the `has-prev` toggle
      and the button handlers; drag code unchanged
- [x] T008 Full gate green (fmt, clippy, test, coverage >= 90%,
      prettier on CSS and locales)

## Phase 3: Deploy and verify

- [ ] T009 Push, one PR, one signed commit, CI green on the exact
      head
- [ ] T010 Merge (user go-ahead), master run green (lint, rust,
      Docker, deploy with DB backup)
- [ ] T011 Verify live SC-1 to SC-5 (drag on a card, button
      visibility and clicks, fade, strip count)
- [ ] T012 Converge 016 (tasks checked, spec Status Complete) and
      converge 015 (its SC-2 gap is closed here)
