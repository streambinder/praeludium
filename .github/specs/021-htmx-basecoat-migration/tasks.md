# Tasks: htmx 4 and Basecoat Migration

**Feature Branch**: `feat/021-htmx-basecoat-migration`

**Spec**: `.github/specs/021-htmx-basecoat-migration/spec.md`
(Status: Ratified 2026-12-27 with owner amendments)

- [x] T001 Spec corrected to the general content
      delivery network rule for third-party assets
- [x] T002 Layout on pinned network assets with
      integrity hashes, theme script, scheme toggle
- [x] T003 Authored style sheet with warm light and
      dark tokens over Basecoat; `style.css` removed
- [x] T004 Basecoat classes on buttons, inputs,
      selects, badges, cards, alerts, and panels
- [x] T005 Inline scripts and handlers moved to
      authored modules loaded only where they run
- [x] T006 Today actions on htmx with plain fallback:
      availability, session, skip, manual, baseline
- [x] T007 Pieces filter, enrollment, mock setup,
      rate, skip, and delete on htmx with fallback
- [x] T008 Settings, language, and recording share,
      revoke, and delete on htmx with fallback
- [x] T009 Error fragments for htmx, error page for
      plain posts, same validation in both modes
- [x] T010 Route tests: fragment, redirect, and
      error path for the migrated actions
- [x] T011 Proposed decision record for the stack
- [x] T012 Visual check: desktop and mobile, light
      and dark, htmx actions, no-JavaScript fallback
- [x] T013 Full gate green (fmt, clippy, test,
      coverage >= 90%, prettier, codespell)
- [ ] T014 Push, branch CI green on the exact head,
      one PR with the numeric report, one signed
      commit
- [ ] T015 Merge (user go-ahead), master run green,
      live verification, converge, fleet verdict
