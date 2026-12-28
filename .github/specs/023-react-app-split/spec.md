# Feature Specification: React App Split and Interface Redesign

**Feature Branch**: `feat/react-app-split`

**Created**: 2026-12-28

**Status**: Ratified by the owner on 2026-12-28,
with the recommendation on every open question
Q-1 to Q-10. Phases 1 to 5 are complete: the app
serves the root paths and the retire phase removed
the templates, the authored CSS and JavaScript, the
render module, and the unmounted HTML handlers.
Fleet verdict accepted on 2026-12-28: this stack is
the fleet frontend standard for new surfaces and
for migrations when a surface is touched, not an
immediate migration plan. Decision record 0007
holds the standard.

**Input**: Split the repository into `./backend` and
`./app`. Port the frontend to React with a REST
dialogue and a client generated from OpenAPI.
Redesign the whole interface for a more modern use.
The feature set does not change.

## Investigation

Cycle 021 moved the interface to htmx 4 and Basecoat
and proved the stack live. The owner now asks what a
client framework gives on this surface, and wants to
try the port on Praeludium itself, with a redesign.
The discussion on 2026-12-28 compared Datastar,
Svelte, React, web components, and hand-written code,
then React with Protobuf RPC against React with REST
and a generated OpenAPI client. The owner chose to
prepare the React and REST variant.

Measured on master `32fc836`, 2026-12-28:

- The backend is one Rust crate: Axum, MiniJinja,
  rusqlite with a bundled SQLite, rust-embed for
  templates, static files, and locales. No Node
  manifest exists in the repository.
- `src/handlers.rs` holds 5,612 lines. It renders
  HTML and answers htmx fragments from the same
  handlers. The domain modules stay separate:
  `db`, `mocks`, `prepmap`, `readiness`,
  `recordings`, `score`, `segments`, `stats`,
  `i18n`, `seed`.
- `templates/` holds 31 MiniJinja files, about 1,100
  lines. `static/app.css` holds 2,043 lines over the
  Basecoat bundle. Authored JavaScript holds about
  1,100 lines in seven modules: theme, layout,
  today, strip, auditions, mock, recorder.
- Third-party assets load from a content delivery
  network at pinned versions: htmx 4.0.2, Basecoat
  1.5.2, Fraunces and Inter from Google Fonts. The
  first load pays about 51 KB gzip for htmx and the
  full precompiled Basecoat bundle, then the network
  cache serves them.
- Six locale catalogs hold 287 keys each: Italian,
  English, German, Spanish, French, Portuguese.
  Language resolution reads the `lang` cookie, then
  `Accept-Language`, then English.
- Authentication sits in the reverse proxy. The
  application serves every route without auth,
  including `/healthz`. The share routes
  `/share/{token}` and `/share/{token}/audio` are
  public by token and bypass the proxy auth.
- The SQLite file is a contract. The schema holds
  theaters, instruments, roles, auditions, pieces,
  piece-audition links, audition links and rounds,
  sessions, availability, settings, recordings,
  mocks and mock items, segments and link segments,
  users, and enrollments. Recordings also live as
  audio files in the data directory.
- Client state is small and named: the theme choice
  in `localStorage`, one timer state per day and
  piece under `praeludium-timer-{day}-{piece}`, and
  the language cookie. No service worker exists.
  The web manifest declares a standalone display
  with any, maskable, and monochrome icons.
- The route table holds 30 current routes and 25
  legacy Italian paths that redirect or forward.
  The inventory below lists every route and page.

The hypothesis has four parts:

1. A React application with a generated client gives
   instant interaction, shared components, and the
   React ecosystem for charts, drag, and tables. The
   generated client removes the class of errors
   where frontend and backend disagree on the wire.
2. The backend keeps every domain rule. It exposes
   the same operations as JSON REST endpoints and
   generates the OpenAPI document from the code.
   Continuous integration regenerates the document
   and the client and fails on drift, so the
   contract cannot lie in silence.
3. The redesign modernizes use, not features: one
   primary surface per task, the timer and the
   recorder as first-class surfaces, denser lists,
   interactive charts, and a mobile navigation that
   fits the hand. The warm identity stays in tokens.
4. The port runs beside the live interface. The API
   lands first next to the HTML. The app grows in
   parallel behind the same proxy. The cutover
   happens only at full functional parity, and the
   templates leave only after the cutover verifies.

The alternatives stay on record:

- Stay on htmx 4 and Basecoat. The stack is live,
  verified, and cheap to maintain. The cost is the
  interaction ceiling of partial swaps and no shared
  components with future React surfaces.
- Svelte 5 with the same REST contract. The bundle
  is smaller and the authoring is lighter. The
  ecosystem for charts, tables, and components is
  smaller, and the owner asked to try React.
- React with Protobuf and ConnectRPC. The contract
  is stronger and streaming is native. The cost is
  the loss of HTTP semantics, a heavier toolchain,
  awkward file transfer, and a pre-1.0 Rust
  implementation. The owner set it aside on
  2026-12-28 in favour of REST with OpenAPI.
- A separate frontend deployable. Two images and two
  deploys for one daily user add failure surface.
  One deployable stays the rule.

## Inventory

Every current route, verified in `src/handlers.rs`
on master `32fc836`. The API column names the REST
operation that replaces the route. Page routes become
app routes with the same path.

| Current route                        | Kind        | Replacement                                     |
| ------------------------------------ | ----------- | ----------------------------------------------- |
| `GET /`                              | page, today | app route `/`, `GET /api/today`                 |
| `POST /availability`                 | action      | `POST /api/availability`                        |
| `POST /availability/delete`          | action      | `DELETE /api/availability/{id}`                 |
| `POST /session`                      | action      | `POST /api/sessions`                            |
| `POST /session/skip`                 | action      | `POST /api/sessions/skip`                       |
| `GET /pieces`                        | page        | app route `/pieces`, `GET /api/pieces`          |
| `POST /pieces/{id}/baseline`         | action      | `PUT /api/pieces/{id}/baseline`                 |
| `POST /pieces/{id}/recordings`       | upload      | `POST /api/pieces/{id}/recordings`              |
| `GET /auditions`                     | page        | app route `/auditions`, `GET /api/auditions`    |
| `POST /auditions/reorder`            | action      | `PUT /api/auditions/order`                      |
| `GET /auditions/{id}`                | page        | app route, `GET /api/auditions/{id}`            |
| `POST /auditions/{id}/enrollment`    | action      | `PUT /api/auditions/{id}/enrollment`            |
| `GET /auditions/{id}/mock`           | page        | app route, `GET /api/auditions/{id}/mock-setup` |
| `POST /auditions/{id}/mock`          | action      | `POST /api/auditions/{id}/mocks`                |
| `GET /auditions/{id}/mock/{mockID}`  | page        | app route, `GET /api/mocks/{mockID}`            |
| `POST .../mock/{mockID}/rate`        | action      | `POST /api/mocks/{mockID}/rate`                 |
| `POST .../mock/{mockID}/skip`        | action      | `POST /api/mocks/{mockID}/skip`                 |
| `POST .../mock/{mockID}/delete`      | action      | `DELETE /api/mocks/{mockID}`                    |
| `GET /auditions/{id}/readiness`      | page        | app route, `GET /api/auditions/{id}/readiness`  |
| `GET /diary`                         | page        | app route `/diary`, `GET /api/diary`            |
| `GET /diary/day/{date}`              | page        | app route, `GET /api/diary/day/{date}`          |
| `GET /diary/piece/{id}`              | page        | app route, `GET /api/pieces/{id}`               |
| `GET /settings`                      | page        | app route `/settings`, `GET /api/settings`      |
| `POST /settings`                     | action      | `PUT /api/settings`                             |
| `POST /settings/language`            | action      | `PUT /api/settings/language`                    |
| `GET /recordings/{id}/audio`         | file        | `GET /api/recordings/{id}/audio`                |
| `POST /recordings/{id}/delete`       | action      | `DELETE /api/recordings/{id}`                   |
| `POST /recordings/{id}/share`        | action      | `POST /api/recordings/{id}/share`               |
| `POST /recordings/{id}/share/revoke` | action      | `DELETE /api/recordings/{id}/share`             |
| `GET /share/{token}`                 | public page | stays server-rendered, see FR-009               |
| `GET /share/{token}/audio`           | public file | stays, same path                                |
| `GET /static/{*path}`                | assets      | app build assets and icons                      |
| `GET /healthz`                       | probe       | stays, same path                                |

Legacy Italian paths, 25 patterns from `/pezzi` to
`/impostazioni`, redirect or forward today. Q-8
decides their fate. The recommendation keeps the
GET redirects and drops the POST forwards at
cutover, because no form posts to them after the
port.

Functional parity checklist, per surface:

- Today: availability windows with presets, add and
  delete; the study strip with the cluster leader
  rule and the hidden-members chip; plan cards with
  suggested minutes; per-piece timers with start,
  pause, resume, the bell at the suggested minutes,
  the screen wake lock, and state in `localStorage`
  across reloads; log a session with confidence and
  note; skip with two-tap confirmation; manual log
  with piece and segment selection; done and
  skipped cards; readiness summary per audition;
  baseline sliders for unrated pieces, with progress
  and the last-baseline transition.
- Pieces: search, audition and kind filters,
  pagination at 24 per page with the state in the
  address, preparation pins with tooltips.
- Auditions: upcoming list ordered by priority,
  drag reorder by mouse, touch, and keyboard with
  the shift animation; past auditions in a separate
  section; enrollment badges; detail with rounds,
  links, choice-cluster subcards with the leader
  rule, enrollment toggle, mock entry, readiness
  entry.
- Mock: setup with the piece pool, create, run with
  one piece at a time, security rating slider that
  resets per piece, note, skip, delete, recording
  upload during the run.
- Diary: preparation map with audition filter chips,
  past pieces only when their audition is selected,
  cluster merge in single-audition views; statistics
  charts; day list with pagination; day detail;
  piece detail with confidence sparkline, session
  history, recordings with playback, share link
  create, copy, and revoke, delete.
- Settings: score formula parameters, audition
  priorities for enrolled upcoming auditions only,
  language selector over six languages.
- Recorder: microphone capture with level meter,
  playback before save, upload as multipart, error
  states for denied permission and missing device.
- Shell: five-section navigation, brand mark, theme
  in three states, system, light, dark, with live
  system following and no flash; web manifest with
  themed icons; every string in six languages with
  plurals and locale decimal separators.

## User Scenarios & Testing

### User Story 1 - The same day, faster in the hand (Priority: P1)

The daily user opens the app on the phone, sees the
plan, starts a timer, logs the session, and records
a take. No action reloads the page. The timer
survives navigation inside the app and a reload.

**Acceptance Scenarios**:

1. **Given** a running timer, **When** the user
   visits another section and returns, **Then** the
   timer shows the true elapsed time and the bell
   still rings at the suggested minutes.
2. **Given** a logged session, **When** the save
   succeeds, **Then** the plan, the strip, and the
   readiness update in place and the scroll position
   holds.
3. **Given** a denied microphone permission, **When**
   the user opens the recorder, **Then** the surface
   explains the state and offers the retry, and no
   other surface breaks.

### User Story 2 - Parity before cutover (Priority: P1)

Every function of the current interface works in the
app before the app becomes the interface. The owner
verifies parity on the checklist, not on impressions.

**Acceptance Scenarios**:

1. **Given** the parity checklist, **When** the owner
   walks it on seeded data and then on the parallel
   deployment, **Then** every item passes or carries
   a named, accepted difference.
2. **Given** the parallel deployment, **When** the
   cutover flips, **Then** the database file, the
   recording files, the share links, and the page
   addresses are the same as before the flip.
3. **Given** a failed cutover check, **When** the
   owner rolls back, **Then** the previous image
   serves the previous interface on the same data,
   with no migration to undo.

### User Story 3 - A contract that cannot drift (Priority: P1)

The backend generates the OpenAPI document from its
code. The app generates its client from the document.
Continuous integration fails when either generation
differs from the committed output. Generated files
stay committed for reproducibility and carry the
generated mark (owner rule, 2026-12-28; see FR-016).

**Acceptance Scenarios**:

1. **Given** a backend change to a response shape,
   **When** continuous integration runs without a
   regeneration, **Then** the drift check fails and
   names the stale file.
2. **Given** the generated client, **When** the app
   calls an endpoint, **Then** no hand-written fetch
   wrapper and no hand-written response type exists
   for that call.

### User Story 4 - A modern surface, a known identity (Priority: P2)

The redesign keeps the warm editorial identity and
the æ mark. Navigation, hierarchy, and density follow
current application conventions. The user recognizes
the product and re-learns nothing about the domain.

**Acceptance Scenarios**:

1. **Given** the today surface on a phone, **When**
   the user looks for the next action, **Then** one
   primary action dominates and the running timer is
   visible without scrolling.
2. **Given** any chart, **When** the user touches or
   hovers a point, **Then** the value appears at once
   with its date or label, in both colour schemes.
3. **Given** the dark scheme, **When** every surface
   renders, **Then** contrast stays at or above the
   current audited ratios.

## Architecture

Repository layout after the split. The root stays
clean under the golden standard: license, ignore
files, agent instructions, the two component
directories, and `.github/`.

```text
backend/    Rust crate, the current src/ and tests/
  src/      domain modules unchanged, api/ new
  tests/    route tests, extended to the JSON API
app/        React application
  src/      routes, components, generated client
  public/   manifest and icons
.github/    workflows, linters, specs, decisions
Dockerfile  multi-stage, one final image
```

The crate moves with `git mv`, so history follows.
Templates, static files, and locales move only at
the phase that retires them. Locales move to the app
when the app owns the strings, under Q-3.

Backend:

- Axum stays. The domain modules do not change
  shape. A new `api` module holds one handler per
  operation, request and response types with serde,
  and the OpenAPI generation. The recommendation is
  utoipa with its Axum integration; Q-2 decides.
- The OpenAPI document generates to a committed
  file, marked as generated. A continuous
  integration job regenerates it and the client
  and fails on any difference.
- Validation and error semantics match today: the
  same rules, the same messages, carried in a JSON
  error body with a stable code and a localized
  message key. The app renders the message.
- Dates, times, and the Rome timezone stay computed
  on the server. The app receives instants and
  display-ready values where the domain owns the
  format, such as the suggested minutes and the
  score. Locale number formatting moves to the app
  with `Intl`, under Q-3.
- File routes stay HTTP: recording upload as
  multipart, audio playback with range support as
  today, share audio public by token.
- The backend serves the app build as static files
  with a fallback to the app entry for client
  routes. API routes, share routes, and `/healthz`
  never fall through to the fallback. Hashed assets
  carry immutable cache headers. The entry document
  carries no cache.
- Authentication does not change. The proxy keeps
  enforcing it. The app and the API sit behind the
  same proxy rule, same origin, no CORS, no token
  in the browser. The share exception stays exact.

App:

- React with Vite and TypeScript. React Router for
  the five sections and the detail routes, with the
  same paths as today. TanStack Query for server
  state, cache, and invalidation. The generated
  client supplies typed functions and query hooks.
  The recommendation is Hey API; Q-2 decides.
- shadcn/ui components on Radix primitives, Tailwind
  CSS at build time. The design tokens carry the
  current palette and fonts. Component defaults rule
  where a component exists, as the owner directed
  for Basecoat on 2026-12-27: customize the palette,
  not the components.
- Route-level code splitting. The recorder, the
  charts, and the mock run load on demand.
- Timer state lives in a store above the router, so
  navigation cannot kill a timer. The store persists
  to `localStorage` under the current key format, so
  a timer started before the cutover survives it.
  The bell and the wake lock keep their behaviour.
- The theme keeps three states and the pre-paint
  script, so no scheme flash appears.
- Strings come from the six catalogs. The
  recommendation moves the catalogs into the app
  and reads them with a small typed helper over the
  same flat keys, with `Intl` plurals and numbers;
  Q-3 decides against a heavier i18n library.

Build and deploy:

- One Dockerfile, three stages: the app build with
  Node, the backend build with Rust, the distroless
  runtime. The runtime image holds the binary and
  the app build. The binary embeds or serves the
  build from a fixed path; the plan picks one and
  records why.
- Continuous integration gains an app job: install
  from the lockfile, typecheck, lint, unit tests,
  build, bundle budget check, and the drift check.
  Dependabot gains the npm ecosystem for `app/`.
  The super-linter configuration covers the new
  tree. Linter configs stay under `.github/linters/`.
- The deploy does not change shape: backup, pull,
  restart, answer check. The answer check extends
  to one API route and the app entry.

Migration phases. The owner ratified a multi-PR
cycle on 2026-12-28, one pull request per phase,
each green and deployable, under Q-1. Every phase
verifies and rolls back on its own.

1. **Split.** Move the crate to `backend/`. No
   behaviour change. Verify: the full gate and a
   live deploy. Rollback: revert the move.
2. **API beside HTML.** Add the JSON API and the
   OpenAPI generation. The HTML interface stays the
   only interface. Verify: route tests per operation
   against seeded data, coverage at or above 90%.
   Rollback: the API is additive; revert removes it.
3. **App in parallel.** Build the app surface by
   surface. Serve it under a parallel path or a
   parallel hostname behind the same proxy auth,
   against the live API and the live data, read and
   write. Verify: the parity checklist per surface
   on seeded data, then the owner walk on the
   parallel deployment. Rollback: remove the
   parallel route; the live interface never moved.
4. **Cutover.** The app takes the root paths. The
   HTML handlers stop serving pages. Verify: the
   checklist on the live deployment, share links,
   manifest install, timer survival across the
   flip. Rollback: the previous image on the same
   data, because no schema change rides this cycle.
5. **Retire.** Remove templates, htmx, Basecoat, the
   authored CSS and JavaScript modules, and the
   render module. Record the decision that
   supersedes 0005. Verify: the gate, the bundle
   report, the line report. Rollback: none needed
   after a verified cutover; Git holds the code.

## Redesign

Principles. Functionality does not change. Use does.

- **One primary action per surface.** Today answers
  one question: what do I study now, and for how
  long. The next plan item leads. Availability,
  manual log, and baseline sit below as secondary
  regions, reachable without competing.
- **The timer is a surface, not a widget.** A
  running timer stays visible across sections as a
  compact bar with piece, elapsed, target, pause,
  and log. The full timer view is large, calm, and
  readable at music-stand distance. The bell and
  the wake lock keep their exact behaviour.
- **The recorder is a surface.** One record control,
  a live level, elapsed time, playback, save or
  discard. Permission and device errors read as
  states with a next step, not as alerts.
- **Navigation fits the hand.** On the phone, a
  bottom tab bar with the five sections replaces
  the two-row header, which existed only because
  Basecoat has no such component. On desktop, a
  slim top bar or a side rail; Q-5 decides. The
  theme toggle and the brand stay in the header.
- **Density with hierarchy.** Lists get denser:
  pieces and auditions read as rows with the score,
  the date, and the state aligned in columns. Cards
  remain for the plan, the mock, and detail
  summaries. Whitespace separates regions, not
  every row.
- **Charts answer touch.** Every chart point and bar
  shows its value at once on hover, focus, and
  touch. The preparation map keeps its tiles and
  pins, with the same filter semantics. Chart
  rendering moves to a maintained library or stays
  authored SVG; Q-6 decides.
- **Motion with a job.** View transitions between
  sections, the drag shift on reorder, and the
  strip swipe keep or gain animation only where the
  motion explains the change. Reduced-motion
  preferences disable it.
- **Identity stays.** Fraunces for display, Inter
  for text, the warm paper palette, the æ mark,
  the three-state theme. The redesign changes
  layout, hierarchy, and interaction. It does not
  change the voice. Fonts stay on the Google Fonts
  network unless Q-4 decides otherwise.
- **Mobile first, desktop complete.** Every surface
  designs at phone width first, then widens. No
  horizontal overflow at 360, 390, or 1280 pixels,
  in both schemes, as the current gate checks.

Out of scope, named so they do not sneak in: push
notifications, offline write queue, metronome or
tuner, new statistics, piece or audition editing in
the interface, multi-user surfaces, and a native
wrapper. Each is an option for a later cycle, not
part of this port. A service worker for offline read
sits in Q-7 because it changes the update model.

## Requirements

- **FR-001**: The repository splits into `backend/`
  and `app/`. The root holds only the golden
  standard entries. One deployable image results.
- **FR-002**: The backend exposes every operation in
  the inventory as JSON REST under `/api/`, with the
  same validation, the same domain results, and
  localized error messages. No domain rule moves to
  the client.
- **FR-003**: The OpenAPI document generates from
  backend code to a committed file. The app client
  generates from the document to committed code.
  Continuous integration regenerates both and fails
  on drift. No hand-written fetch wrapper or
  response type duplicates the generated client.
- **FR-004**: The app covers the parity checklist in
  full before cutover, on the same page paths as
  today. Deep links, refresh, and back navigation
  work on every route.
- **FR-005**: Timers keep start, pause, resume, the
  bell, the wake lock, and `localStorage` persistence
  under the current key format. A timer survives
  in-app navigation, reload, and the cutover.
- **FR-006**: The recorder keeps capture, level
  meter, playback, multipart upload, and its error
  states. Audio playback keeps range support.
- **FR-007**: The six languages keep every string,
  plural form, and locale number format. No string
  hardcodes in a component. Language choice
  persists in the current cookie.
- **FR-008**: The theme keeps three states, live
  system following, persistence, and no flash. The
  manifest and the themed icons keep working, and
  an installed instance updates to the app.
- **FR-009**: The share page and share audio stay
  public by token at the same paths. The share page
  stays server-rendered minimal HTML, so a shared
  link opens fast with no application bundle and no
  auth. Existing tokens keep working.
- **FR-010**: The database schema does not change in
  this cycle. No migration rides the port. The data
  directory, the recording files, and the backup
  flow do not change.
- **FR-011**: Authentication does not change. The
  proxy enforces it for the app and the API. Same
  origin, no CORS configuration, no credential in
  the browser beyond the proxy rule.
- **FR-012**: Templates, htmx, Basecoat, and the
  authored CSS and JavaScript modules leave only in
  the retire phase, after a verified cutover. Until
  then the live interface stays deployable at every
  phase.
- **FR-013**: A decision record captures the stack
  change and the fate of decision 0005. The owner
  ratifies it with this specification or at cutover,
  under Q-9.
- **FR-014**: The redesign follows the principles
  above. No new feature enters under redesign
  cover. An idea that adds function stops and goes
  to the owner as an option.
- **FR-015**: Where a React built-in or a
  battle-tested community component or library
  covers a need, the app uses it and does not
  reimplement it custom (owner rule, 2026-12-28).
  Custom code stays only where no proven
  equivalent exists, and the pull request declares
  each remaining custom surface. The cutover audit
  found the shell already on React Router, TanStack
  Query, Radix through shadcn/ui, lucide icons, the
  generated client, and native inputs and details
  elements. Declared follow-up candidates, wider
  than a cutover change: statistics and readiness
  charts to a maintained chart library under Q-6,
  drag reorder to a maintained drag library, tile
  tooltips to the Radix tooltip, and the string
  helper against a maintained i18n library under
  Q-3. Custom by domain, no proven equivalent:
  the timer store with its bell and wake lock, the
  recorder, the preparation map, and the
  sparkline.
- **FR-016**: Generatable files stay committed for
  reproducibility, lockfiles included, and are
  marked as generated where the mechanism exists
  (owner rule, 2026-12-28, corrected the same day
  from an earlier no-commit direction): the
  OpenAPI document and the generated client carry
  `linguist-generated` in `.gitattributes`, and the
  client files carry the generator do-not-edit
  header. The document carries no comment syntax,
  so the attribute is its mark. Regeneration, not
  hand editing, is the only write path, and the
  drift check enforces it.

## Success Criteria

- **SC-001**: The parity checklist passes in full on
  seeded data and on the parallel deployment, item
  by item, with every accepted difference named.
- **SC-002**: Backend coverage stays at or above 90%
  lines. Every API operation has route tests for
  success, validation error, and not-found where the
  operation can miss. Frontend unit tests cover the
  timer store, the theme, the i18n helper, and the
  drag reorder logic. One end-to-end smoke walks
  today, log, diary, and settings on seeded data.
- **SC-003**: The initial app load stays at or below
  200 KB gzip of JavaScript and CSS, route-split so
  the recorder and charts load on demand. The report
  compares against the current first load and names
  every growth. First contentful paint on the
  parallel deployment is measured and reported
  against the current interface.
- **SC-004**: No horizontal overflow at 360, 390, or
  1280 pixels on any surface, in both schemes.
  Contrast holds the audited ratios from cycle 021.
  Keyboard operation covers navigation, forms, drag
  reorder, and the mock run.
- **SC-005**: The drift check fails on a deliberate
  contract change without regeneration, proven once
  in the pull request. The full gate stays green:
  format, clippy, backend tests and coverage,
  typecheck, lint, frontend tests, build, bundle
  budget, prettier, codespell.
- **SC-006**: Cutover verifies on the live
  deployment: the checklist, an existing share link,
  the installed manifest instance, a timer started
  before the flip, and the answer check on the app
  entry and one API route. The report names lines
  added and removed per tree, the remaining
  hand-written frontend code, and the estimated cost
  to port the other surfaces.

## Risks

- **Contract drift.** OpenAPI derives from code, so
  a stale document generates a lying client. The
  drift check in continuous integration is the
  mitigation, and it is not optional.
- **First paint.** A client application paints after
  JavaScript loads. The current interface paints
  from server HTML. Route splitting, a small entry,
  and immutable asset caching bound the cost. The
  measurement in SC-003 decides if the cost is
  acceptable, before cutover.
- **Timer and recorder regressions.** Both depend on
  browser APIs with sharp edges: wake lock release
  on visibility change, audio context resume, media
  recorder MIME types per browser. The port keeps
  the current logic as the reference and tests the
  store and the states, then verifies on the phone.
- **i18n regressions.** Six catalogs, plurals, and
  decimal separators move layers. A missing key
  must fail the build or the test gate, never render
  a raw key to the daily user.
- **Parallel-run divergence.** Two interfaces on one
  database invite a write path that only one
  interface validates. The API owns validation from
  phase 2, and the HTML handlers keep theirs until
  retire. No phase writes through a path the other
  interface cannot read.
- **Scope growth.** A redesign invites features.
  FR-014 stops them at the owner. The parity
  checklist is the scope fence.
- **Dependency weight.** The app adds the npm
  ecosystem to a repository that has none. Lockfile,
  Dependabot, and the bundle budget keep it honest.
  The owner rule from cycle 021, assets from a
  network wherever possible, does not survive a
  build-time framework; Q-4 records the exception.

## Questions (ratified 2026-12-28)

- **Q-1**: Cycle shape. One pull request with one
  signed commit is the standing rule, but five
  phases with a parallel deployment do not fit one
  reviewable change. Recommendation: ratify a
  multi-PR cycle, one PR per phase, each green and
  deployable, with this specification as the
  umbrella and the checklist as the gate.
- **Q-2**: Contract tooling. Recommendation: utoipa
  on the backend and Hey API for the client, for
  typed functions and TanStack Query hooks from one
  generation. Alternative: aide on the backend,
  Orval for the client.
- **Q-3**: Strings. Recommendation: the six catalogs
  move into `app/`, a small typed helper reads the
  flat keys, `Intl` handles plurals and numbers,
  and a test fails on a missing key in any language.
  Alternative: a full i18n library with namespaces.
- **Q-4**: Asset rule exception. React and Tailwind
  build at build time, so the cycle 021 rule, assets
  from a network wherever possible, ends for this
  surface. Fonts can stay on the Google Fonts
  network or bundle with the app. Recommendation:
  bundle the fonts, one origin, no third-party
  request at runtime, and record the exception in
  the decision record.
- **Q-5**: Desktop navigation. Recommendation: a
  slim top bar on desktop, a bottom tab bar on the
  phone, one component with two presentations.
  Alternative: a side rail on desktop.
- **Q-6**: Charts. Recommendation: a maintained
  React chart library for statistics and readiness,
  authored SVG only for the preparation map tiles
  and the sparkline. Alternative: authored SVG
  everywhere, as today.
- **Q-7**: Service worker. Recommendation: none in
  this cycle. The manifest install keeps working
  without one, and the update model stays simple.
  Offline read is a later cycle if the owner wants
  it.
- **Q-8**: Legacy Italian paths. Recommendation:
  keep the GET redirects at cutover, drop the POST
  forwards, and delete the redirects in a later
  cleanup when logs show no traffic. Alternative:
  keep everything.
- **Q-9**: Decision record. Recommendation: a new
  record 0007 supersedes 0005 for Praeludium and
  states the fleet question stays open until the
  owner verdict after cutover. Alternative: amend
  0005 in place. Owner verdict on 2026-12-28 after
  live use: record 0007 is the fleet frontend
  standard for new surfaces and for migrations when
  a surface is touched, with no immediate migration
  of Foedus or Vigor Cockpit, and record 0005 stands
  superseded.
- **Q-10**: Cutover gate. Recommendation: the owner
  walks the parity checklist on the parallel
  deployment, the daily user tries the parallel app
  for real sessions, and only then the flip.
  Alternative: owner-only verification, faster and
  thinner. Owner decision on 2026-12-28 after the
  parallel walk: the daily-user trial is skipped
  and the cutover goes direct.
