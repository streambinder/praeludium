# Feature Specification: Email and Password Authentication

**Feature Branch**: `feat/025-email-password-auth`

**Created**: 2026-12-31

**Status**: Ratified by the owner on 2026-12-31.
Amended by the owner on 2027-01-01: the Resend webhook
is optional (FR-025, FR-033), because the mail provider
plan allows one webhook endpoint and another service
already uses it.

**Input**: Add registration and login to the
application. Registration uses email and password only,
with a confirmation email. Without a session, the site
shows an empty landing page with login and registration.
An unconfirmed email lands on a page that requests a new
confirmation link. A confirmed user with no configured
profile lands on a first-setup page that selects the
user instrument or instruments. An environment variable
disables registrations while existing users keep logging
in. The existing diary migrates by hand, with no data
loss, and the reverse-proxy Basic Auth then goes away.

## Investigation

Measured on master `85dc693`, 2026-12-31.

The application has no authentication. The current user
is a compile-time constant: `App.current_user_id` takes
`SEEDED_USER_ID = 1` at start (`backend/src/main.rs:72`,
`backend/src/db.rs:41-45`). No session cookie exists. No
handler reads an authorization header. The reverse proxy
enforces Basic Auth in front of the whole site, and the
application serves every route, health check included,
without authentication. The one public surface by design
is `/share/{token}` and its audio route.

The schema holds 18 tables (`backend/src/db.rs:328-472`).
Only `enrollments` carries a user reference today. The
diary table `sessions`, and `mocks`, `availability`,
`recordings`, and `settings`, carry no user column. Every
query on those tables is global. A second user today
would read, change, and delete the existing diary. The
change is mechanical but wide: the constant user goes
away, and each domain handler takes the session user.

| Table group                                             | Nature today       | This cycle              |
| ------------------------------------------------------- | ------------------ | ----------------------- |
| `theaters`, `instruments`, `roles`                      | seed catalog       | stays global            |
| `auditions`, `audition_rounds`, `audition_links`        | seed catalog       | stays global            |
| `pieces`, `piece_audition`, `segments`, `link_segments` | seed catalog       | stays global            |
| `users(id, name)`                                       | one live row       | gains account columns   |
| `enrollments(user_id, audition_id, weight)`             | per user           | unchanged               |
| `sessions` (the diary)                                  | personal, unscoped | gains `user_id`         |
| `mocks`, `mock_items`                                   | personal, unscoped | `user_id` on `mocks`    |
| `availability`                                          | personal, unscoped | gains `user_id`         |
| `recordings`                                            | personal, unscoped | gains `user_id`         |
| `settings(key, value)`                                  | personal, global   | becomes `user_settings` |

The seed step upserts catalog rows at every start and
never writes users, enrollments, or diary rows
(decisions 0002 and 0003). The existing user row and the
diary are safe from the seed. They stay safe when the
new authentication tables stay out of the seed.

Code-side migration creates only the canonical schema
(unciae AGENTS.md section 26, decision 0006). New columns
on existing tables therefore reach the live database
only through the manual migration, and the manual
migration runs before the new code starts. A merge to
the default branch deploys automatically, and the
post-deploy check requests `/api/today` without
credentials (`.github/workflows/push.yml:182`). With
authentication active that check receives 401, so the
check changes in the same change (FR-052).

The reference implementation for the email semantics is
the email authentication of a sibling application by the
same owner, measured on its master of 2026-12-31. This
specification copies its semantics: the pending
registration model, the anti-enumeration responses, the
send caps, and the registrations gate. One divergence is
required. The sibling closes the login route when mail
is unconfigured, because a second identity provider
covers login there. This application has email login
only, so login stays active without mail configuration
(FR-026).

Pieces carry no instrument. The instrument of a piece
derives through `piece_audition` and
`auditions.instrument_id`. The seeded repertoire serves
one instrument today. Instrument selection therefore
gates the profile and filters auditions by default; it
does not hide pieces in this cycle (FR-038).

## Requirements

### Landing and session states

- **FR-001**: Without a valid session, the site shows
  an empty landing page with login and registration. The
  landing page loads no domain data. Every domain API
  route answers 401 without a session.
- **FR-002**: The public surface without a session is
  exactly: the application shell and its assets, the
  health check, `/share/{token}` and its audio route,
  and the authentication routes named in this
  specification. No other route serves data.
- **FR-003**: Registration creates no user row. A
  registration writes a pending registration that expires
  after 7 days. The user row exists only after the
  confirmation link is consumed (FR-012).
- **FR-004**: An unconfirmed email has no session state.
  After registration, and from a dedicated route, the
  site shows a landing page that states that a
  confirmation email is on its way and offers a
  request-new-link form. The form answer is generic
  (FR-029). A login attempt with pending credentials
  answers the generic 401 of FR-016, indistinguishable
  from wrong credentials.
- **FR-005**: A session whose user has no instrument row
  lands on the first-setup page (FR-036). Domain API
  routes answer 403 with a `profile_incomplete` error
  code until the profile is complete, except the
  current-user route, logout, the instrument list, and
  the profile save route.
- **FR-006**: The frontend derives its landing state
  from the server on every load: no session, session
  with incomplete profile, or session with complete
  profile. The frontend never decides access alone; the
  backend answers 401 and 403 as the authority.
- **FR-007**: `GET /api/auth/me` answers the session
  state for a valid session: the account email, the
  verification state, and the selected instruments. The
  route answers 401 without a session.

### Registration and email confirmation

- **FR-008**: Registration takes an email address, a
  password, and the interface language. No social login
  exists in this cycle. No name field exists in this
  cycle.
- **FR-009**: The email address normalizes by trim and
  lowercase, nothing else. Validation rejects an address
  over 254 characters, a local part over 64 characters,
  spaces, a leading, trailing, or doubled dot in the
  local part, and a domain with fewer than two labels or
  a top-level label under two letters. Invalid input
  answers 400.
- **FR-010**: The password holds 12 to 128 runes and
  differs from the email local part, case-insensitive.
  No composition rule applies. The stored hash is
  Argon2id with the OWASP minimum parameters
  (m = 19456 KiB, t = 2, p = 1, 16-byte salt, 32-byte
  key) in PHC string form. Hash computations run under
  a concurrency bound of 4 and off the async runtime
  threads.
- **FR-011**: A confirmation email goes through Resend.
  The link carries the token in the URL fragment, never
  in the path or query, so the token reaches no server
  log. The confirmation page reads the fragment, removes
  it from the browser history, and consumes the token
  only on an explicit user action, so a mail scanner
  with JavaScript cannot burn the link.
- **FR-012**: Consuming a valid confirmation token
  creates the user row with the pending email, password
  hash, and language, sets `email_verified_at` to the
  consumption time, and deletes the pending row. When
  the address gained an account in the meantime, the
  pending row is deleted and the pending password never
  applies. The answer distinguishes only these two
  outcomes; an invalid, expired, or consumed token
  answers 400 with a generic invalid-link error.
- **FR-013**: Re-registering a pending address after
  the cooldown of FR-031 replaces the pending password
  and language and extends the pending expiry to 7 days
  from the new registration. A parallel registration
  race answers generically for the losing request, and
  the winning email stays valid.
- **FR-014**: The request-new-link route sends a new
  confirmation email only when a live pending
  registration exists for the address. Every other case
  answers the same generic success and sends nothing. A
  malformed address answers 400; the input is the only
  distinction the route makes.
- **FR-015**: Email templates are fixed text with no
  user-supplied content: the link, the expiry, and an
  ignore-this-email line. Templates exist in the six
  application languages. The registration language
  selects the template, with English as the fallback.
  The Resend request carries an idempotency key derived
  from the purpose and the token row, a purpose tag with
  no address in it, and a 15-second timeout.

### Login, session, and password

- **FR-016**: Login takes email and password. Every
  failure answers the same 401 generic error, after
  exactly one Argon2id comparison. A malformed address,
  an unknown address, a pending registration, and a
  wrong password each run a dummy or real comparison, so
  timing and body separate no case.
- **FR-017**: A successful login creates a server-side
  session. The cookie carries an opaque 32-byte token.
  The database stores only the SHA-256 hash of the
  token, the user reference, and the creation and expiry
  times, in a `login_sessions` table. The cookie sets
  `HttpOnly`, `Secure`, `SameSite=Lax`, and `Path=/`.
  The session expires absolutely 30 days after creation.
- **FR-018**: Logout deletes the session row and expires
  the cookie. A password reset and a password change
  revoke sessions as FR-020 and FR-021 state. An expired
  or revoked cookie is no session (FR-001).
- **FR-019**: Every mutating route checks the `Origin`
  header against the application origin, login included.
  `SameSite=Lax` and the origin check together carry the
  cross-site request forgery defense. No CORS allowance
  opens.
- **FR-020**: Password reset is in scope. The reset
  request route answers generically for every address
  and sends mail only to a verified account. The reset
  link follows FR-011: fragment token, explicit action,
  new-password form on the landing page. The new
  password validates before the token consumes, so a
  weak password answers 400 and the token stays live.
  Consumption sets the new hash and revokes every
  session of the user. No automatic login follows.
- **FR-021**: An authenticated user changes the password
  with the current password. The change revokes every
  other session and keeps the current one. A wrong
  current password answers the generic 401.
- **FR-022**: The client address for rate limits comes
  from `X-Forwarded-For` only when the direct peer sits
  in `TRUSTED_PROXIES`, a comma-separated list of
  addresses and CIDR ranges. An invalid entry logs an
  error and is dropped; it never widens trust. Without
  the variable, the forwarded header is ignored.

### Registrations gate and mail configuration

- **FR-023**: `REGISTRATIONS_ENABLED` gates new
  registrations. Absent, `1`, `true`, or `yes` opens
  registrations. `0`, `false`, or `no` closes them. Any
  other value closes them and logs an error at start.
  Parsing trims and lowercases. The variable is read at
  every request, not cached at start.
- **FR-024**: With registrations closed, the register
  route answers 403 `registrations are disabled` before
  validation and before any lookup. No mail sends and no
  row writes. Login, pending confirmation, new-link
  requests, and password reset for existing accounts
  stay intact. The frontend hides the create-account
  action and shows a localized message on an unexpected 403.
- **FR-025**: No dedicated mail flag exists. The mail
  surface derives from complete configuration:
  `MAIL_PROVIDER` (only `resend`), `MAIL_API_KEY`,
  `MAIL_FROM`, `MAIL_REPLY_TO`, `MAIL_HASH_KEY` (at
  least 16 characters), and `FRONTEND_URL` (http or
  https, host present, no query or fragment).
  `MAIL_WEBHOOK_SECRET` is optional (amendment
  2027-01-01): a complete set without it opens the
  surface, and suppressions simply never land. With no
  mail variable set, the surface is closed and start
  logs one information line. With a partial or invalid
  set, the surface is closed and start logs an error
  naming the missing or invalid classes, never the
  values. A present but malformed
  `MAIL_WEBHOOK_SECRET` is an invalid class like any
  other: the surface stays closed and the error log
  names the class, so a mistyped optional secret never
  silently disables suppressions while the deployment
  claims a configured webhook. `FRONTEND_URL` alone
  and the kill switch alone do not count as partial
  configuration.
- **FR-026**: The mail gate covers registration, the
  new-link request, and the reset request only. Login,
  logout, the session, and `GET /api/auth/me` stay
  active with mail unconfigured. This divergence from
  the reference implementation is required: email login
  is the only login here, and a closed mail surface must
  never lock out an existing user. A mail-gated route
  with the surface closed answers 404, except the
  register route under closed registrations, which
  answers the 403 of FR-024 first.
- **FR-027**: `GET /api/auth/config` is public and
  answers exactly two booleans: `email_auth_enabled` and
  `registrations_enabled`. The frontend fails closed on
  the mail boolean: an error or malformed answer hides
  the email actions. The frontend fails open on the
  registrations boolean: a missing field shows
  create-account, and the backend stays the authority.
- **FR-028**: `MAIL_KILL_SWITCH` stops sending without
  closing the surface. Values `1`, `true`, and `yes`
  stop sends; empty, `0`, `false`, and `no` allow them.
  With the switch on, registration, new-link, and reset
  requests answer the generic success, send nothing, and
  write no pending or token row. An invalid value logs
  an error at start, and mail-sending requests then fail
  with a 500 mail-not-configured error.

### Anti-enumeration and anti-bombardment

- **FR-029**: Registration, new-link, and reset-request
  answers are generic and identical for a new address, a
  registered address, a pending address, a suppressed
  address, a reached cap, the kill switch, and a
  provider error. Only invalid input (400) and the
  closed-surface and closed-registrations gates answer
  distinctly. Registration hashes the password before
  any address lookup, so timing separates no case. A
  case-only duplicate address in the database refuses
  silently with the generic answer.
- **FR-030**: Confirmation and reset tokens are 32
  random bytes, base64url without padding. The database
  stores only the SHA-256 hash. A confirmation token
  expires after 24 hours; a reset token after 60
  minutes. Consumption is atomic and single-use. A new
  token invalidates every earlier token for the same
  address and purpose: one live link per purpose.
- **FR-031**: Mail sends obey a 15-minute cooldown per
  address across purposes, so confirmation and reset
  block each other, plus caps of 3 sends per address per
  day, 5 per client address per hour, 20 per client
  address per day, and 100 sends per day in total. The
  send ledger records real sends only, keyed by an
  HMAC-SHA256 address key under the stable
  `MAIL_HASH_KEY`, never by the address in clear. The
  reservation commits before the provider call; a
  provider error deletes the ledger row and kills the
  token, and the answer stays generic. Ledger rows older
  than 30 days and expired tokens clean up
  opportunistically.
- **FR-032**: Login attempts cap at 10 per client
  address and address-key pair in 15 minutes, counting
  successful attempts too. Over the cap, login runs the
  dummy comparison and answers the generic 401. The
  attempt ledger keys by the same HMAC address key and
  cleans up after 24 hours.
- **FR-033**: The Resend webhook is optional
  (amendment 2027-01-01). With a valid
  `MAIL_WEBHOOK_SECRET`, the webhook route sits outside
  the mail gate, so suppressions land even with the
  surface closed. The route verifies the Svix signature
  over the raw body with the secret. An invalid
  signature answers 401 and a malformed event 400. A
  complaint event and a permanent bounce suppress the
  address by address key; transient bounces do nothing.
  A suppressed address receives no authentication mail,
  silently. With the secret absent or empty, the route
  is closed and answers a generic 404, and start logs
  one information line naming the disabled webhook when
  the mail surface is open. Registration, new-link, and
  reset mail work the same with or without the webhook;
  only suppressions never land.
- **FR-034**: Authentication responses carry
  `Cache-Control: no-store`. The token landing pages
  carry a `Referrer-Policy: no-referrer` header. The
  `MAIL_HASH_KEY` value is stable for the life of the
  deployment: rotating it invalidates the ledger,
  suppression, and attempt keys, and the operations
  documentation states this.

### Profile and instruments

- **FR-035**: A `user_instruments` table links users to
  instruments, primary key on the pair, cascading on
  user deletion. The profile is complete exactly when at
  least one row exists for the user. No completeness
  flag column exists.
- **FR-036**: The first-setup page lists the seeded
  instruments and requires at least one selection. The
  save writes the selection and lands the user on the
  home page. The same selection edits later in settings,
  and the edit keeps at least one instrument: a save
  with zero selections answers 400.
- **FR-037**: Registration collects no profile data. The
  instrument selection is the whole first setup in this
  cycle. The display name stays out of the profile.
- **FR-038**: The audition list filters by the user
  instruments by default. An explicit all-instruments
  view stays available. Pieces stay visible to every
  authenticated user with a complete profile. Enrollment
  stays the only gate of the daily plan, as today.
- **FR-039**: A new user starts with no enrollments, an
  empty diary, no mocks, no availability, and no
  recordings. Scoring coefficients take the code
  defaults until the user changes them.

### Data scoping

- **FR-040**: The catalog stays global and seeded:
  theaters, instruments, roles, auditions, audition
  rounds, audition links, pieces, segments,
  piece-audition links, and link segments. The seed
  never writes users, pending registrations, sessions,
  or any per-user table.
- **FR-041**: The diary `sessions`, `mocks`,
  `availability`, and `recordings` tables gain a
  `user_id` column, not null, referencing `users`.
  `mock_items` scopes through its mock. `settings`
  becomes `user_settings(user_id, key, value)`.
  `enrollments` is unchanged. Recording files keep their
  random names; only the row gains the owner.
- **FR-042**: Every domain query scopes by the session
  user. A resource of another user answers 404, never
  403, on read, change, and delete alike, so existence
  never confirms. The constant current user, the
  `SEEDED_USER_ID` constant, and the `ensure_test_user`
  residue are removed. The enrollment toggle writes no
  users row.
- **FR-043**: `pieces.difficulty` and `pieces.target_bpm`
  stay global seed values in this cycle. A per-user
  override is a later decision. The share routes stay
  public by token (FR-002); recording management scopes
  to the owner (FR-042).
- **FR-044**: Client-side state scopes by user. The
  practice timer storage key includes the user identity,
  and logout clears user-scoped client state, so a second
  user on the same browser inherits nothing.

### Contract, languages, and quality gates

- **FR-045**: The authentication routes join the OpenAPI
  document, and the generated client regenerates in the
  same change. The contract drift job stays green.
  Generated files stay committed and marked generated.
- **FR-046**: Every new interface string and API error
  exists in the six languages, in both catalogs:
  `backend/locales/*.json` and `app/src/locales/*.json`.
  Email templates follow FR-015.
- **FR-047**: Backend line coverage stays at or above
  90%. The app bundle stays inside its initial-load
  budget. Tests pin the semantics of this specification:
  configuration derivation and partial-configuration
  logging, registrations-gate parsing and per-route
  behavior with the gate closed, generic answers
  identical across address classes, token expiry,
  single-use, and one-live-link, pending replacement and
  expiry, confirmation of an address that gained an
  account, send caps and cooldown, kill switch,
  suppression and webhook signature, the optional
  webhook in each secret state (absent, valid,
  malformed), login cap and dummy
  comparison, reset with a weak password keeping the
  token, session cookie flags, expiry and revocation,
  origin check, login active with mail unconfigured,
  profile gate, and cross-user isolation for every
  per-user resource.

## Migration and Cutover

The live database migrates by hand, once, run by the
owner on the production host. The code-side schema
creates the canonical tables and columns for a fresh
database only. No migration script is committed; the
repository keeps the result and this record.

- **FR-048**: The sending domain is a new dedicated
  subdomain of the form `mail.<service-domain>`, with
  tracking off. Its DNS records and the mail secrets
  (the API key and the hash key; the webhook secret
  only when the optional webhook of FR-033 is used)
  live in the infrastructure repository, secrets in the
  vault. Creating the domain in Resend is an owner
  prerequisite (see Prerequisites).
- **FR-049**: Registrations start closed. The
  infrastructure change that adds the mail environment
  sets `REGISTRATIONS_ENABLED` to false. The proxy Basic
  Auth stays active through the whole migration and the
  first verification.
- **FR-050**: The implementation change is ready and
  green on its exact head, unmerged, before the
  migration window opens. A merge deploys, so the merge
  waits for the migrated database.
- **FR-051**: In a planned window, the owner stops the
  service, takes a backup, and verifies it with
  `integrity_check`. Pre-migration counts and checksums
  record: diary session count, total minutes, and
  maximum identifier; mock and mock-item counts;
  recording, availability, enrollment, and settings
  counts; and an ordered-dump hash per personal table.
  One transaction then rebuilds the personal tables with
  `user_id` backfilled to the existing sole user,
  converts `settings` to `user_settings` for that user,
  creates the authentication tables, and sets the
  existing user parameters by hand: the account email,
  `email_verified_at`, one instrument row, and the
  password hash. Assertions inside the transaction abort
  it untouched on any unexpected count. The password
  hash comes from a repository helper that reads the
  password without echo and prints only the PHC string;
  the plaintext never appears in arguments, shell
  history, or a file. After the transaction,
  `foreign_key_check` is empty, `integrity_check` is
  clean, and every count and checksum matches the
  pre-migration record apart from the added columns.
- **FR-052**: The merge then deploys the new code still
  behind the proxy Basic Auth. The post-deploy check
  requests `/healthz` for success and expects 401 from
  `/api/today` without a session cookie, replacing the
  unauthenticated success check. Verification confirms:
  the existing user logs in with the migrated password,
  the diary is complete against the recorded counts,
  registration answers 403, and the domain API answers
  401 without a cookie.
- **FR-053**: Only after FR-052 verification does a
  separate infrastructure change remove the Basic Auth
  from the proxy. The share routes stay public as today.
  Verification from outside confirms: the landing page
  shows no data, the domain API answers 401 without a
  session, login works, and no domain data sits in the
  shell or bundle. Registrations open only by a later
  explicit owner decision, through the environment
  variable.
- **FR-054**: Rollback before the proxy change restores
  the database backup and the previous image; the Basic
  Auth never left, so the prior state returns whole.
  Rollback after the proxy change re-enables the Basic
  Auth first; the migrated database pairs only with the
  new code, so the previous image returns only together
  with the database backup.

## Out of Scope

- Social or federated login of any provider.
- Account deletion and data export. Both return as a
  decision before registrations open to the public.
- Per-user difficulty or target-tempo overrides
  (FR-043).
- A display name or any profile field beyond
  instruments.
- An administration interface, user management, or
  roles and permissions beyond the session user.
- Webhook effects beyond address suppression.
- Repertoire seed data for further instruments.

## Success Criteria

- **SC-001**: The existing diary survives migration
  measurably: session count, total minutes, maximum
  identifier, and the ordered-dump hashes of the
  personal tables match the pre-migration record, with
  the added owner column as the only difference.
- **SC-002**: Without a session, the landing page and
  every domain API answer carry no domain data, and the
  public surface is exactly the list in FR-002.
- **SC-003**: A new address registers, confirms through
  the emailed link, selects an instrument, and reaches
  an empty diary with the catalog visible. An
  unconfirmed address reaches only the new-link landing
  page and the generic login refusal.
- **SC-004**: With registrations closed, registration
  answers 403 and creates nothing, while the existing
  user logs in, confirms a pending registration, and
  resets a password without change.
- **SC-005**: Generic answers for registration, new-link,
  reset-request, and login are byte-identical across the
  address classes of FR-029 and FR-016, and the send and
  login caps of FR-031 and FR-032 hold under test.
- **SC-006**: Two fixture users cannot read, change, or
  delete each other's diary sessions, mocks,
  availability, recordings, enrollments, settings, or
  instruments; every cross-user attempt answers 404.
- **SC-007**: With mail unconfigured, the existing user
  still logs in and uses the diary; mail-gated routes
  answer as FR-026 states, and partial configuration
  logs the missing classes without values.
- **SC-008**: The cutover completes with no window in
  which the diary is public and no window in which the
  existing user is locked out: Basic Auth covers the
  migration and first verification, and leaves only
  after the migrated login is proven.
- **SC-009**: Continuous integration is green on the
  exact head: backend coverage at or above 90%, app
  tests and typecheck, bundle inside budget, contract
  drift clean, and all six languages present in both
  catalogs and in the email templates.

## Prerequisites

- The owner creates the dedicated sending subdomain in
  Resend, with tracking off, and provides the DNS
  records and the vault secrets (API key and hash key)
  for the infrastructure change of FR-048 and FR-049.
  No webhook endpoint is required.
- The owner schedules the migration window of FR-051 and
  runs the migration on the production host.

## Open Questions for the Owner

None. The design recommendations ratified on 2026-12-31
answer the model questions: the pending registration
model over a restricted session, reset in scope,
registrations closed at cutover, a dedicated sending
subdomain, a 30-day session, and global difficulty
values for this cycle.
