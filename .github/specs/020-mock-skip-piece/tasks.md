# Tasks: Skip a Piece in a Mock

**Feature Branch**: `feat/020-mock-skip-piece`

**Spec**: `.github/specs/020-mock-skip-piece/spec.md`
(Status: Ratified 2026-12-25)

- [x] T001 `Skipped` on the mock item and the mock; note
      marker derivation in `mock_by_id`
- [x] T002 Skip endpoint and route; rating refuses a
      skipped item
- [x] T003 Run page current, history, and last-step logic
      over the skipped state
- [x] T004 Progress and skipped count on the run page,
      audition history, readiness history, and day card
- [x] T005 Skip button and skipped badge in the run
      template
- [x] T006 `mock.skip`, `mock.mark_skipped`,
      `mock.skipped`, and `mock.skipped_count` in all six
      locales
- [x] T007 Unit and route tests: skip current, skip rated,
      all skipped, diary and preparation exclusion
- [x] T008 Full gate green (fmt, clippy, test, coverage >= 90%, prettier, codespell)
- [ ] T009 Push, branch CI green on the exact head, one PR,
      one signed commit
- [ ] T010 Merge (user go-ahead), master run green, live
      verification, converge
