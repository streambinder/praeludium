# Authentication in the Application, Email and Password

## Status

Ratified by the owner on 2026-12-31 with cycle 025.

This record supersedes decision 0003 in part: sign-in
enters scope, and the users table holds one row per
account instead of one row for a single user. The core
of decision 0003 stands: migrate writes no data, users
are never seed data, and the seed covers the catalog
only. This record amends decision 0007 in one line:
authentication no longer stays in the proxy.

## Context and Problem Statement

The application serves one user behind reverse-proxy
Basic Auth. The code holds the current user as a
constant, and the personal tables carry no user column.
The owner wants registration and login in the
application, so further users can keep their own diary,
mocks, and enrollments, and the proxy Basic Auth can
leave.

Three constraints bind the choice. The existing diary
must survive with no data loss, and the live database
migrates by hand once, before the merge deploys the new
code (decision 0006 pattern, unciae AGENTS.md section
26). The confirmation email must not turn the
application into a mail spammer or an address oracle. A
registration planted on an address the registrant does
not own must never arm a password on an account.

A sibling application by the same owner runs email
authentication in production with measured semantics:
a pending registration model, generic anti-enumeration
answers, send caps with a cross-purpose cooldown, and a
registrations gate. Cycle 025 copies those semantics
instead of designing new ones.

## Considered Options

1. Keep authentication in the proxy. Basic Auth stays
   the only gate, accounts are proxy configuration, and
   the application keeps the constant user. Multi-user
   data separation stays impossible, because the
   application never learns who asks.
2. Federated login only. An external identity provider
   carries accounts and passwords. The application gains
   a provider dependency and a redirect flow, and every
   user needs an account at that provider.
3. Email and password in the application, pending
   registration model. Registration writes a pending
   row; the user row exists only after the confirmation
   link is consumed. Sessions are server-side cookies.
   Registrations close through an environment variable.
4. Email and password in the application, immediate
   user with a restricted session. Registration creates
   the user at once, and an unconfirmed session reaches
   only a confirmation page. A planted registration arms
   a password on the address before its owner confirms,
   which is the pre-hijacking shape option 3 removes.

## Decision Outcome

Decided option: option 3, in cycle 025.

Email and password are the only credential in this
cycle. The pending model, the generic answers, the send
caps, the token rules, and the registrations gate copy
the measured sibling semantics. The session is an
opaque cookie token with only its hash stored, expiring
absolutely after 30 days, revocable at logout, reset,
and password change. Mail state derives from complete
configuration with no dedicated flag. One divergence
from the sibling is deliberate: login stays active when
mail is unconfigured, because email login is the only
login here and a configuration gap must never lock out
an existing user.

The profile is the instrument selection. A user with no
instrument row reaches only the first-setup page, and
the domain API refuses with 403 until the selection
exists. The audition list filters by the user
instruments by default; pieces stay visible to every
authenticated user; enrollment stays the plan gate.

The catalog stays global and seeded. The diary, mocks,
availability, recordings, and settings gain the user
column or the per-user table. Cross-user access answers
404, never 403.

The live database migrates by hand in a planned window:
backup, recorded counts and checksums, one transaction
with assertions, the existing user parameters set by
hand in the database, and verification against the
recorded counts. The merge deploys behind the proxy
Basic Auth, the migrated login is verified, and only
then does a separate infrastructure change remove the
Basic Auth. Registrations start closed and open only by
an explicit later decision.

## Consequences

- Positive: the application knows its user, so every
  personal row scopes by owner and a second user cannot
  read or delete the first diary.
- Positive: no account exists before address ownership
  is proven, and no answer separates a registered
  address from an unknown one.
- Positive: registrations close without touching
  existing logins, so the cutover proves the migrated
  account before any new account can appear.
- Positive: the proxy Basic Auth leaves only after the
  in-application login is verified live, so no window
  exposes the diary and no window locks the existing
  user out.
- Negative: the application now owns credential
  security: password hashing, token handling, rate
  limits, mail sending, and suppression handling are
  owned surface that the proxy carried before.
- Negative: the schema change needs the manual table
  rebuild before the merge. The deploy cannot precede
  the migration, and the migration window stops the
  service.
- Negative: account deletion and data export stay out
  of this cycle. Both need a decision before
  registrations open to the public.
- Neutral: users are still never seeded. Accounts
  arrive through registration or through the one manual
  migration of the existing row.
- Neutral: the share page stays public by token, as
  today. Recording management scopes to the owner.
