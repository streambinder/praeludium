# Implementation Plan: Email and Password Authentication

**Branch**: `feat/025-email-password-auth`

**Spec**: `.github/specs/025-email-password-auth/spec.md`
(Status: Ratified by the owner on 2026-12-31)

## Summary

Authentication moves into the application. A new
backend `auth` module holds the pending registration
model, the mail surface, the session cookie, and the
rate limits. The constant current user leaves; every
domain handler takes the session user and scopes its
queries. The frontend gains landing states derived
from `GET /api/auth/me` and `GET /api/auth/config`.
The live database migrates by hand before the merge;
no migration script is committed.

## Technical Context

- Backend: Rust, axum, rusqlite, utoipa. New exact-pinned
  crates: `argon2` (password hash, PHC), `sha2` (token
  and address-key hashes), `hmac` (address key and Svix
  signature), `base64ct` or the encoding support inside
  `argon2` for base64url tokens, `reqwest` with rustls
  and minimal features for the Resend call. Each crate
  is battle-tested and removes more code than it adds.
- App: React, TanStack Query, React Router, shadcn/ui
  primitives. No new frontend dependency.
- Schema, canonical CREATE only in `migrate`:
  `users` gains `email` (unique), `password_hash`,
  `email_verified_at`, `language`, `created_at`;
  `sessions`, `mocks`, `availability`, `recordings`
  gain `user_id`; `settings` becomes
  `user_settings(user_id, key, value)`; new tables
  `pending_registrations`, `email_tokens`,
  `login_sessions`, `user_instruments`,
  `email_send_ledger`, `email_suppressions`,
  `auth_attempts`. The seed writes catalog rows only.
- API additions under `/api/auth/`: `config`, `me`,
  `register`, `resend`, `verify`, `login`, `logout`,
  `password/reset`, `password/reset/confirm`,
  `password`, `profile/instruments`, `email/webhook`;
  plus `GET /api/instruments` for the setup page. The
  audition list gains an explicit all-instruments view;
  the default filters by the user instruments.
- Mail configuration derives from the environment at
  request time for the registrations gate and at start
  for the startup log; the mail sender sits behind a
  trait so tests record sends without a network.
- Time comes from an injectable clock in tests; token
  expiry, cooldown, and caps test without sleeping.

## Constitution Check

- One cycle, one pull request, one signed commit: spec,
  plan, tasks, and implementation together.
- Schema change with a recorded decision (0008) and a
  manual migration path before implementation, per
  Data Compatibility and decision 0006.
- Code-side migration creates the canonical schema
  only. The live migration is manual, once, outside
  the repository.
- Backend coverage at or above 90%, tests next to the
  code, cross-user isolation tests per resource.
- Generated OpenAPI document and client regenerate in
  the same change and stay marked generated.
- No personal data in code, fixtures, commits, or pull
  request text. Fixture users are generic.

## Steps

1. **Backend schema and scoping.** Canonical schema,
   remove the constant user, thread the session user
   through every domain query, 404 cross-user.
2. **Backend auth.** Pending registration, mail surface
   and templates in six languages, gates, caps,
   session cookie, reset and change, optional webhook
   suppressions (amendment 2027-01-01: the mail surface
   opens without `MAIL_WEBHOOK_SECRET`, and the webhook
   route then answers a generic 404), hash-password
   helper example.
3. **Contract.** Regenerate the OpenAPI document and
   the client; backend locales in six languages.
4. **Frontend.** Landing states, auth routes, profile
   setup, settings instruments and password, logout,
   timer storage scoped by user, app locales.
5. **Deploy check.** Post-deploy check on `/healthz`
   plus an expected 401 from `/api/today`.
6. **Migration package.** Outside the repository:
   script, runbook, and a fixture test that proves the
   diary counts survive.
7. **Verify.** Local gates, screenshots of each landing
   state at mobile and desktop widths, push, green CI
   on the exact head, open the pull request. The merge
   waits for the manual migration and the owner word.
