# Feature Specification: App-Only Locales

**Feature Branch**: `feat/app-only-locales`

**Created**: 2027-01-01

**Status**: Ratified by the owner on 2027-01-01. The
owner ordered the removal of the backend catalogs
after the investigation below. The order is the
ratification of the direction. This cycle records
the contract that the removal creates.

**Input**: Remove `backend/locales` entirely. Only
`app/` translates. The API returns codes, message
keys, interpolation arguments, and structured data.
The app renders every display string from its own
catalog.

## Investigation

Measured on master `7b97163`, 2027-01-01.

The backend catalogs hold 311 keys in six languages.
The app catalogs hold 357 keys in six languages.
307 keys exist in both, with identical values.
Only four keys exist only in the backend:
`err.invalid_event`, `err.invalid_signature`,
`err.mail_not_configured`, and
`err.origin_forbidden`.

The backend code references 44 keys. The rest of the
backend catalog is dead weight. Each app catalog
edit risks drift against the backend copy.

The catalogs date from the server-rendered
interface. Cycle 023 split `backend/` and `app/`.
The retire phase removed the templates. The API
kept localized strings, so the catalogs stayed.
Decision 0007 recorded that state as neutral.

The localized strings in the API today are:

- The `message` field of the error body.
- The `message` field of the auth message body.
- `forecastWhy` on the piece score.
- `val` on statistic rows: a duration or a fraction.
- `label` on distribution bands: a minute range.

The app already translates error keys. Its
`errorMessage` helper prefers `messageKey` and
falls back to the backend `message`. The app
ignores the auth message body. It shows its own
catalog text for the generic message and for the
password change. The app formats durations, dates,
and numbers itself in most places.

Internal data builders also compute display strings
that no API field exposes: page titles, tile
tooltips, chart tooltips, mean labels, and a
recordings summary. That code is template residue.

The auth email templates are a hardcoded match in
the backend. Mail leaves from the backend, so the
templates stay in the backend. No new backend
catalog replaces them.

The public share page renders no catalog text. It
shows a piece title and a date in `dd/mm/yyyy`
form. The date format stays. Only the formatter
moves out of the translation module.

## Requirements

- FR-001: The `backend/locales` directory goes
  away. The Dockerfile stops copying it.
- FR-002: The backend holds no translation catalog
  and no translate function. Language resolution
  and validation stay: the user language
  preference, the settings answer, and the email
  language need them.
- FR-003: The error body carries `code`,
  `messageKey`, and `messageArgs`. It carries no
  localized `message`. A raw internal cause never
  reaches the wire.
- FR-004: The auth message body carries
  `messageKey` only.
- FR-005: The piece score carries the forecast
  reason as a kind and a name. The app translates
  `forecast.reason_<kind>` with the name.
- FR-006: A statistic row carries structured
  numbers: minutes for a time row, touched and
  total for a coverage row. The app formats the
  value.
- FR-007: A distribution band carries its minute
  edges. The app formats the range label.
- FR-008: The four backend-only error keys move
  to the app catalogs in all six languages, with
  the existing translations.
- FR-009: The app error helper interpolates
  `messageArgs` into the translated text.
- FR-010: Dead display code goes away with the
  catalogs: internal titles, tile and chart
  tooltips, mean labels, and the recordings
  summary that no API field exposes.
- FR-011: The share page keeps its exact visible
  form, date included.
- FR-012: The OpenAPI document and the generated
  client regenerate from the new contract. The
  drift check passes.
- FR-013: Backend and app tests cover the new
  contract. Coverage stays at or above 90 percent.

## Out of Scope

- The email templates stay a backend match.
- Seed catalog names, piece titles, and segment
  labels are data. They stay as stored.
- No schema change. No new dependency.
