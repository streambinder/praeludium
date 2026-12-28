# Tasks: React App Split and Interface Redesign

**Feature Branch**: `feat/react-app-split`

**Spec**: `.github/specs/023-react-app-split/spec.md`
(Status: Ratified 2026-12-28)

## Phase 1 - Split

- [x] T001 Spec with investigation, inventory, and
      ratified questions Q-1 to Q-10
- [x] T002 Plan, tasks, and decision record 0007
- [x] T003 Move the crate to `backend/` with
      `git mv`, history preserved
- [x] T004 Scaffold `app/`: React, Vite, TypeScript,
      Tailwind, shadcn/ui base, palette and font
      tokens, bundled fonts, placeholder surface
- [x] T005 Dockerfile, workflows, ignore files, and
      Dependabot on the new paths, app job in CI
- [x] T006 Full gate green: backend fmt, clippy,
      test, coverage >= 90%, app typecheck, lint,
      test, build, Docker build, seeded smoke
- [x] T007 Push, branch CI green on the exact head,
      one pull request, merge on the owner go-ahead,
      master run green, live verification

## Phase 2 - API beside HTML

- [x] T008 `api` module with one handler per
      inventory operation and shared validation
- [x] T009 utoipa OpenAPI document and Hey API
      client committed, marked as generated, drift
      check in CI
- [x] T010 Route tests per operation, coverage gate,
      drift check proven on a deliberate change
- [x] T011 Pull request, merge on the owner
      go-ahead, live verification

## Phase 3 - App in parallel

- [x] T012 Shell, router, theme, i18n catalogs and
      helper, generated client wiring
- [x] T013 Today surface: strip, plan, timer store,
      recorder, baseline, availability
- [x] T014 Pieces, auditions, detail, drag reorder
- [x] T015 Mock setup and run, diary, settings
- [x] T016 Parity checklist per surface, bundle
      budget, overflow and contrast gates
- [x] T017 Pull request for the phase, owner walk on
      the parallel deployment

## Phase 4 - Cutover

- [x] T018 Daily-user trial on the parallel app:
      skipped by owner decision on 2026-12-28 after
      the parallel walk, direct cutover
- [x] T019 App on the root paths, legacy GET
      redirects kept, POST forwards dropped, /app/
      permanent redirects to the root, component
      audit under FR-015 with declared follow-ups
- [x] T020 Live verification: checklist, share link,
      manifest, timer across the flip, answer check
      (cutover live on the root paths before retire)

## Phase 5 - Retire

- [x] T021 Remove templates, htmx, Basecoat, authored
      CSS and JavaScript, render module, the unmounted
      HTML handlers, the embedded `/static/` tree, and
      the minijinja, rust-embed, and form_urlencoded
      direct dependencies. The backend locale catalogs
      stay: the API answers with localized error
      messages and domain display labels, and the
      catalogs now compile in with `include_str`.
- [x] T022 Bundle and line report in parity.md,
      specification converged. Fleet verdict accepted
      on 2026-12-28 and recorded in decision 0007.
