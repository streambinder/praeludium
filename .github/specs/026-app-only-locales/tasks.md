# Tasks: App-Only Locales

**Feature Branch**: `feat/app-only-locales`

**Spec**: `.github/specs/026-app-only-locales/spec.md`
(Status: Ratified by the owner on 2027-01-01)

## Phase 1 - Backend Contract

- [x] T001 Error body and auth message body carry
      keys and arguments only
- [x] T002 Forecast reason, statistic rows, and
      distribution bands carry structured values
- [x] T003 Language module keeps resolution and
      validation only; catalogs and translate
      functions go away
- [x] T004 Dead display code goes away: internal
      titles, tile and chart tooltips, mean labels,
      recordings summary
- [x] T005 `backend/locales` and its Dockerfile
      copy go away; share page date stays exact

## Phase 2 - App Contract

- [x] T006 Four backend-only error keys move to
      the app catalogs in six languages
- [x] T007 Error helper interpolates message
      arguments, with no backend message fallback
- [x] T008 Diary, readiness, and piece pages
      format and translate structured values
- [x] T009 OpenAPI document and generated client
      regenerate; drift check passes

## Phase 3 - Verification

- [x] T010 Backend tests, clippy, format, and
      coverage at or above 90 percent
- [x] T011 App typecheck, lint, tests, and build
- [x] T012 Grep proof: no backend catalog, no
      translate function, no localized API string
- [x] T013 Branch CI green on the exact head,
      then the pull request opens
