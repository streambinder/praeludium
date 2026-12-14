# Tasks: Ranked "Cosa studiare oggi" Strip and Collapsed Plan Generator

**Feature Branch**: `feat/study-strip-013-spec`

**Created**: 2026-12-05

**Status**: Draft

## Phase 1: Strip data, home layout, styles, locales

- [x] T001 Add the `ranked` field to `TodayData` in `src/handlers.rs`
- [x] T002 Compute the full `build_plan(today)` list in `handle_today`, after `fill_today_plan`
- [x] T003 Stamp the preparation levels of the strip items with the plan helper
- [x] T004 Add the strip section to `templates/today.html` after the readiness partial, in both branches
- [x] T005 Render one compact card per ranked item, pool as one card with the "A scelta" badge, practiced pieces with no marker
- [x] T006 Move the availability form into a collapsed "Genera piano di studio" details in the no-availability branch, in the panel with the manual log
- [x] T007 Move the manual log details into the availability panel in the availability branch, and remove the standalone panel
- [x] T008 Add the strip styles to `static/style.css` (horizontal scroll, fixed-width cards, no JavaScript)
- [x] T009 Add `today.generate_plan` and `today.study_today` to all 6 locales, and retire `today.what`

## Phase 2: Tests

- [x] T010 Integration test: strip order and count match `build_plan`, plan cards agree
- [x] T011 Integration test: strip and collapsed generator render with no availability and an open baseline
- [x] T012 Integration test: both details collapsed in one panel, in both branches
- [x] T013 Unit test in `src/handlers.rs` if the ranking needs one
- [x] T014 Full gate green: fmt, clippy, test, coverage with the exact CI command, prettier on locales and CSS

## Phase 3: Deploy and verify

- [x] T015 Backup of the live database before the merge
- [x] T016 Merge the implementation PR with rebase and watch the master run green
- [x] T017 Live verification of SC-1 to SC-7 on the home page
- [x] T018 Close the cycle: spec status to Complete, converge PR
