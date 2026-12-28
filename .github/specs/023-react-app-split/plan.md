# Implementation Plan: React App Split and Interface Redesign

**Branch**: `feat/react-app-split`

**Spec**: `.github/specs/023-react-app-split/spec.md`
(Status: Ratified 2026-12-28, recommendations on
Q-1 to Q-10)

## Summary

The repository splits into `backend/` and `app/`.
The Rust crate moves with `git mv` and keeps every
domain rule. A JSON REST API under `/api/` grows
beside the HTML interface, with the OpenAPI document
generated from the code by utoipa and the TypeScript
client generated from the document by Hey API.
Continuous integration regenerates both and fails on
drift. The React application covers the parity
checklist in parallel, then takes the root paths at
cutover. Templates, htmx, and Basecoat leave only in
the retire phase. The database schema does not
change in this cycle.

## Technical Context

- Backend: Rust, Axum, rusqlite with bundled SQLite,
  utoipa for OpenAPI. MiniJinja left at retire.
- App: React, Vite, TypeScript, React Router,
  TanStack Query, shadcn/ui on Radix, Tailwind CSS
  at build time, bundled Fraunces and Inter fonts.
- Strings: the six catalogs move into `app/` in the
  app phase, a typed helper reads the flat keys,
  `Intl` handles plurals and numbers, and a test
  fails on a missing key.
- One deployable image: Node stage builds the app,
  Rust stage builds the backend, distroless runtime
  holds the binary and the app build. The binary
  serves the build with a fallback for client routes.
  API, share, and health routes never fall through.
- Authentication stays in the reverse proxy. Same
  origin, no CORS, share exception exact.
- Desktop navigation is a slim top bar. The phone
  gets a bottom tab bar. Charts use a maintained
  React library, authored SVG only for the
  preparation map and the sparkline. No service
  worker in this cycle.

## Constitution Check

- Multi-PR cycle ratified under Q-1: one pull
  request per phase, each green on its exact head
  before opening, each deployable, rebase merge on
  the owner go-ahead.
- No schema change, no migration, no data move.
  The share links, page addresses, timer storage
  key, theme states, and manifest keep working.
- Backend coverage at or above 90% lines. Frontend
  unit tests cover the timer store, the theme, the
  i18n helper, and the drag reorder logic.
- Decision record 0007 supersedes 0005. Fleet
  verdict accepted on 2026-12-28: this stack is the
  fleet frontend standard for new surfaces and for
  migrations when a surface is touched, not an
  immediate migration plan.

## Phases

1. **Split.** Move the crate to `backend/` with
   `git mv`. Scaffold `app/` with React, Vite,
   TypeScript, Tailwind, shadcn/ui tokens, bundled
   fonts, and a placeholder surface that serves no
   traffic. Update the Dockerfile, workflows,
   ignore files, and Dependabot. No behaviour
   change. Verify: full backend gate, app gate,
   Docker build, seeded smoke. Rollback: revert.
2. **API beside HTML.** Add the `api` module, one
   handler per inventory operation, serde types,
   utoipa annotations, the committed OpenAPI
   document marked as generated, the generated
   Hey API client, and the
   drift check. The HTML interface stays the only
   interface. Verify: route tests per operation,
   coverage gate, drift check proven on a deliberate
   change. Rollback: revert the additive API.
3. **App in parallel.** Build the surfaces against
   the live API behind the same proxy auth, surface
   by surface: shell and theme, today with timer and
   recorder, pieces, auditions and detail, mock,
   diary, settings. Verify: parity checklist per
   surface on seeded data, bundle budget, overflow
   and contrast gates. Rollback: remove the parallel
   route.
4. **Cutover.** The app takes the root paths. Legacy
   Italian GET redirects stay, POST forwards drop.
   Verify: checklist on the live deployment, share
   link, installed manifest, timer across the flip,
   answer check on the app entry and one API route.
   Gate: owner checklist walk and daily-user trial
   on the parallel app. Rollback: previous image on
   the same data.
5. **Retire.** Done 2026-12-28. Templates, htmx,
   Basecoat, the authored CSS and JavaScript
   modules, the render module, the unmounted HTML
   handlers, and the embedded static tree are gone.
   The locale catalogs stay: the API error body and
   the domain labels read them. Full gate, bundle
   report, and line report stand in parity.md.

## Risks and Gates

- Contract drift: the regeneration check is a
  required job, not an optional one.
- First paint: measured on the parallel deployment
  against the current interface before cutover,
  initial load at or below 200 KB gzip.
- Timer and recorder: current logic is the
  reference, store and states under unit test, phone
  verification before cutover.
- Scope growth: the parity checklist is the fence,
  FR-014 sends new features to the owner.
