# Tasks: Email and Password Authentication

**Feature Branch**: `feat/025-email-password-auth`

**Spec**: `.github/specs/025-email-password-auth/spec.md`
(Status: Ratified by the owner on 2026-12-31)

## Phase 1 - Backend Schema and Scoping

- [x] T001 Canonical schema: account columns on `users`,
      `user_id` on diary, mocks, availability,
      recordings, `user_settings`, auth tables
- [x] T002 Remove the constant current user and the
      test-user residue; session user extractor
- [x] T003 Scope every domain query by the session
      user; cross-user answers 404
- [x] T004 Cross-user isolation tests for diary, mocks,
      availability, recordings, enrollments, settings,
      instruments

## Phase 2 - Backend Auth

- [x] T005 Mail configuration derivation, partial-set
      logging, kill switch, registrations gate, config
      route
- [x] T006 Pending registration, confirmation token,
      new-link route, Resend sender, templates in six
      languages
- [x] T007 Login, session cookie, logout, origin check,
      trusted proxies, login cap
- [x] T008 Password reset and change, session revocation
- [x] T009 Send caps, cooldown, ledger, suppressions,
      Svix webhook
- [x] T010 Profile instruments routes, audition list
      default filter, hash-password helper
- [x] T011 Auth semantics tests: gates, generic answers,
      tokens, caps, cookie flags, profile gate, login
      without mail configuration

## Phase 3 - Contract and Frontend

- [x] T012 Regenerate OpenAPI document and client;
      backend locales in six languages
- [x] T013 Landing states: no session, unconfirmed
      new-link, profile setup, application shell
- [x] T014 Auth routes: verify and reset fragment
      handling with explicit action
- [x] T015 Settings instruments edit, password change,
      logout, timer storage scoped by user
- [x] T016 App locales in six languages; frontend
      guard and landing tests

## Phase 4 - Migration Package and Ship

- [x] T017 Post-deploy check on `/healthz` plus expected
      401 from `/api/today`
- [x] T018 Manual migration script and runbook outside
      the repository; fixture test with diary counts
      before and after
- [x] T019 Local gates: format, clippy, backend tests
      and coverage, app typecheck, lint, tests, build,
      bundle budget, contract drift, prettier, codespell
- [x] T020 Screenshots of each landing state at mobile
      and desktop widths on fixture data
- [x] T021 One signed commit, push, green CI on the
      exact head, open the pull request; the merge waits
      for the manual migration and the owner word
- [x] T022 Amendment 2027-01-01: optional Resend
      webhook; mail surface opens without the webhook
      secret, route closed with a generic 404, malformed
      secret stays an invalid configuration class
