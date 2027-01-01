# Implementation Plan: App-Only Locales

**Branch**: `feat/app-only-locales`

**Spec**: `.github/specs/026-app-only-locales/spec.md`
(Status: Ratified by the owner on 2027-01-01)

## Summary

The backend stops translating. Its catalogs, its
translate functions, and its display formatters go
away. The API contract changes in five places: the
error body, the auth message body, the forecast
reason, statistic rows, and distribution bands.
The app formats and translates those values from
structured data. Decision 0009 records the change
and supersedes the locale point of decision 0007.

## Technical Context

- Backend: Rust, axum, utoipa. The `i18n` module
  becomes a `language` module. It keeps the
  supported language list, validation, and
  resolution from cookie and `Accept-Language`.
- `OpError` loses the localized message and the
  language parameter. Arguments become plain
  strings. The internal-error constructor logs the
  cause and answers the generic key.
- Data builders lose the language parameter where
  language only fed display strings. Settings and
  auth keep language where the preference or the
  email needs it.
- Statistic rows gain `minutes`, `touched`, and
  `total`. Distribution bands gain `minMinutes`
  and `maxMinutes`. The forecast reason becomes
  `forecastReasonKind` and `forecastReasonName`.
- App: React. The error helper interpolates
  `messageArgs`. Diary and readiness format
  statistic values. The diary formats band labels.
  The piece page translates the forecast reason.
- The four backend-only error keys move to the app
  catalogs with their existing translations.
- The share page formats its date inside the
  recordings module. The visible form is unchanged.
- Generated files regenerate with
  `npm run generate:client` in `app/`.

## Constitution Check

- One cycle, one pull request, one signed commit:
  spec, plan, tasks, decision, and implementation
  together.
- CI is the source of truth: lint, rust, app, and
  contract jobs green on the exact head before the
  pull request opens.
- Coverage stays at or above 90 percent. Tests
  change with the contract. Non-test code never
  changes to satisfy a test.
- Minimal owned surface: the change deletes a
  duplicated catalog and dead display code. It
  adds no dependency.
- No schema change. The production database opens
  unchanged.
