# Tasks: Audition Taxonomy and Per-User Priority

**Feature Branch**: `feat/022-audition-taxonomy`

**Spec**: `.github/specs/022-audition-taxonomy/spec.md`
(Status: Ratified 2026-12-27)

- [x] T001 Spec with investigation and ratified
      questions
- [x] T002 Canonical schema: taxonomy tables, audition
      links, obligation check, unique index, enrollment
      weight
- [x] T003 Derived name and taxonomy joins on every
      audition read
- [x] T004 Seed data, seed step, report, and comparison
      for the taxonomy tables
- [x] T005 Reorder on enrollment weights, enrolled
      upcoming auditions only
- [x] T006 Detail page canonical theater and city;
      drag handle and priority badge for enrolled rows
      only
- [x] T007 Statistics, diary mocks, and piece search
      on the derived name
- [x] T008 Tests: derived names, constraints, per-user
      weight, reorder scope, seed coverage
- [x] T009 Accepted decision record for the taxonomy
      and the weight move
- [x] T010 Full gate green (fmt, clippy, test,
      coverage >= 90%, prettier, codespell)
- [ ] T011 Push, branch CI green on the exact head,
      one pull request, one signed commit, manual
      migration proposal in the report
- [ ] T012 Manual live migration with backup and
      verification, merge on the owner go-ahead, master
      run green, live verification, converge
