# React Application with Generated REST Client

## Status

Accepted on 2026-12-28 with cycle 023. This record
supersedes decision 0005. All five phases are
complete: the cutover serves the root paths and the
retire phase removed the templates, the authored
CSS and JavaScript, the render module, and the
minijinja, rust-embed, and form_urlencoded direct
dependencies. Fleet verdict accepted on 2026-12-28,
after live use of the completed pilot: this stack
is the fleet frontend standard for new surfaces and
for migrations when a surface is touched. It is
not an immediate migration plan: Foedus and Vigor
Cockpit stay as they are until their own work
touches them.

## Context and Problem Statement

Cycle 021 proved htmx 4 and Basecoat live on the
whole interface. The owner then compared the client
framework options on this surface and asked to try
the port on Praeludium itself, with a redesign of
the interface at unchanged functionality. The
comparison covered Datastar, Svelte, React, web
components, hand-written code, React with Protobuf
RPC, and React with REST and a generated OpenAPI
client.

## Considered Options

1. Stay on htmx 4 and Basecoat. Live, verified, and
   cheap to maintain. The cost is the interaction
   ceiling of partial swaps and no shared components
   with future React surfaces.
2. Svelte 5 with the same REST contract. Smaller
   bundle, lighter authoring, smaller ecosystem for
   charts, tables, and components.
3. React with Protobuf and ConnectRPC. Stronger
   contract and native streaming. The cost is the
   loss of HTTP semantics, a heavier toolchain,
   awkward file transfer, and a pre-1.0 Rust
   implementation.
4. React with REST and a client generated from
   OpenAPI. Instant interaction, shared components,
   the React ecosystem, and a generated client that
   removes the class of errors where frontend and
   backend disagree on the wire.

## Decision Outcome

Chosen option: option 4, in cycle 023 as a multi-PR
port beside the live interface. The repository
splits into `backend/` and `app/`. The backend
exposes JSON REST under `/api/` and generates the
OpenAPI document from its code with utoipa. The app
generates its client from the document with Hey
API. Continuous integration regenerates both and
fails on drift. The app is React with Vite,
TypeScript, React Router, TanStack Query, and
shadcn/ui on Radix with Tailwind CSS at build time.

Owner directives carried into the port: reuse the
library built-ins as much as possible, customize
only the palette and the font, defaults carry every
component the library covers. Owner rule of
2026-12-28, recorded at the cutover: wherever
possible, use React built-in or battle-tested
community components and libraries; do not
reimplement custom. Custom code stays only where
no proven equivalent exists, declared in the pull
request. The cutover audit declared the follow-up
candidates: maintained chart and drag libraries,
the Radix tooltip, and the string helper against a
maintained i18n library. Generated files stay
committed for reproducibility and are marked as
generated (owner rule, 2026-12-28): the OpenAPI
document and the generated client carry
`linguist-generated` in `.gitattributes`, the
client carries the generator header, and the drift
check keeps regeneration the only write path. The
cycle 021 asset rule, third-party assets from a
network wherever possible, ends for this surface: a
build-time framework bundles its assets, and the
fonts bundle with the app, one origin, no
third-party request at runtime.

Fleet standard, verdict of 2026-12-28. A fleet web
surface splits into `backend/` and `app/`. The app
is React with Vite, TypeScript, React Router,
TanStack Query, and shadcn/ui on Radix with
Tailwind CSS at build time. The backend exposes
JSON REST and generates the OpenAPI document from
its code. The app generates its client from the
document. Both generated outputs stay committed and
carry `linguist-generated` in `.gitattributes`, with
do-not-edit headers where the generator supports
them. Continuous integration regenerates both and
fails on drift. React built-in or battle-tested
community components and libraries cover every need
they can cover. Custom code stays only where no
proven equivalent exists, declared in the pull
request. One Docker image carries the backend and
the app build. The backend serves both on one
origin. The standard applies to new surfaces and
to a migration when its surface is touched. It
does not schedule an immediate migration of the
existing surfaces. Adoption, when it happens,
follows the pilot pattern: build the app in
parallel beside the live interface, cut over at
parity, then purge the retired layer. No schema
change rides the port, so the rollback is the
previous image on the same data.

## Consequences

- Positive: one component vocabulary for future
  React surfaces, typed calls end-to-end, charts
  and drag from maintained libraries.
- Positive: a new surface, or Foedus and Vigor
  Cockpit when touched, starts from a proven
  pattern instead of a new comparison. Each
  adoption still runs its own parallel, cutover,
  and purge phases with its own parity checklist.
- Positive: the port runs beside the live
  interface, the cutover flips only at full parity,
  and the rollback is the previous image on the
  same data because no schema change rides the
  cycle.
- Negative: a Node build and the npm ecosystem enter
  the repository. Lockfile, Dependabot, and the
  bundle budget keep them honest.
- Negative: routing, state, and types duplicate on
  the client, and the first paint waits for
  JavaScript. Route splitting and the measured
  budget bound the cost before cutover.
- Negative: the OpenAPI document derives from code,
  so a stale document generates a lying client. The
  drift check is required, not optional.
- Neutral: the share page stays server-rendered
  minimal HTML, generated in Rust code with no
  template engine. Authentication stays in the
  proxy. The mobile application stays outside this
  web-surface standard.
- Neutral: the backend locale catalogs stay,
  compiled in with `include_str`, because the API
  error body and the domain display labels are
  localized on the server. The initial app load
  measures 146,639 bytes gzip against the 204,800
  budget.
