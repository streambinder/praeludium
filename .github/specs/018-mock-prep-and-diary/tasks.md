# Tasks: Mock Ratings in Preparation and Diary

**Feature Branch**: `feat/018-mock-prep-and-diary`

**Spec**: `.github/specs/018-mock-prep-and-diary/spec.md`
(Status: Ratified 2026-12-22)

## Phase 1: Mock observations in the score

- [x] T001 Add `mock_observations` and the date merge helper
- [x] T002 Read merged observations in tiles, weakest list,
      and best-member scoring; keep tile minutes and session
      counts on study sessions only
- [x] T003 Recency and decay follow the ratified Q-2
- [x] T004 Today plan confidence and days-since read mock
      observations in scope
- [x] T005 Coverage touch requires a rated same-audition item

## Phase 2: Diary surface

- [x] T006 Diary days union query with mock badge data
- [x] T007 Day page mock cards linking to the summary
- [x] T008 Locale keys in all six locales

## Phase 3: Tests

- [x] T009 Unit tests: confidence term, scope, recency,
      decay, coverage touch
- [x] T010 Integration tests: tile move, diary day and badge,
      day page link, mock-only day, plan confidence
- [x] T011 Full gate green (fmt, clippy, test, coverage >= 90%, prettier, codespell)

## Phase 4: Deploy and verify

- [x] T012 Push, branch CI green on the exact head, one PR,
      one signed commit
- [x] T013 Merge (user go-ahead), master run green (lint,
      rust, Docker, deploy with DB backup)
- [x] T014 Verify live SC-1 to SC-5; delete any verification
      mock through the UI
- [ ] T015 Converge 018 (tasks checked, spec Status Complete)
