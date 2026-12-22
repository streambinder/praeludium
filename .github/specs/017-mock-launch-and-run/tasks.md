# Tasks: Mock Launch Choices and Run History

**Feature Branch**: `feat/017-mock-launch-and-run`

**Spec**: `.github/specs/017-mock-launch-and-run/spec.md`
(Status: Ratified 2026-12-22)

## Phase 1: Pool and launch form

- [x] T001 Extend `mock_pool` with the `best_only` flag: round
      filter, then cluster collapse to the best member by the
      readiness preparation score
- [x] T002 Rework `mock_setup.html`: all/sample radios, sample
      size without `max`, cluster checkbox, size field enabled
      only in sample mode
- [x] T003 Update `handle_mock_create` and `handle_mock_setup`
      for `mode` and `best_only`; drop `PoolCount`
- [x] T004 Add `mock.all_pieces`, `mock.sample`,
      `mock.sample_count`, `mock.best_only` to all six locales;
      remove `mock.count` when unread

## Phase 2: Run history and optional marker

- [x] T005 Stamp `Optional` on `MockItem` from the link flag
- [x] T006 Add the `Past` list to the run data and render the
      compressed history below the current piece
- [x] T007 Render the optional badge on the current piece, in
      the history rows, and in the final summary
- [x] T008 Add `mock.played` to all six locales

## Phase 3: Hindemith movements

- [x] T009 Set seed pieces 41 to 45 to «I movimento» through
      «V movimento»

## Phase 4: Tests

- [x] T010 Unit tests: cluster collapse, tie break, round order,
      optional stamp
- [x] T011 Integration tests: launch defaults, sample count,
      best-only count, history rows, badge, Hindemith movements;
      update the existing mock tests to the new fields
- [x] T012 Full gate green (fmt, clippy, test, coverage >= 90%,
      prettier on locales, codespell)

## Phase 5: Deploy and verify

- [x] T013 Push, branch CI green on the exact head, one PR, one
      signed commit
- [x] T014 Merge (user go-ahead), master run green (lint, rust,
      Docker, deploy with DB backup)
- [x] T015 Verify live SC-1 to SC-6; delete any verification
      mock through the UI
- [x] T016 Converge 017 (tasks checked, spec Status Complete)
