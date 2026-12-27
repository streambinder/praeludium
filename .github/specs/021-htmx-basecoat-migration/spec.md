# Feature Specification: htmx 4 and Basecoat Migration

**Feature Branch**: `feat/021-htmx-basecoat-migration`

**Created**: 2026-12-27

**Status**: Ratified 2026-12-27 with owner amendments

**Input**: Migrate the whole Praeludium interface to
server-rendered HTML with htmx 4 for interaction and
Basecoat for the design system. Third-party assets
load from a content delivery network wherever
possible, in general and not only for htmx and
Basecoat. Dark mode ships in the same cycle. The migration proves or rejects the stack
for the other web surfaces.

## Investigation

The current interface is server-rendered MiniJinja with
hand-written CSS and JavaScript. Measured on master
`0e7d824`:

- `static/style.css` holds 2,115 lines and 36,460 bytes,
  8,478 bytes gzipped. Every page loads the whole file.
- `static/recorder.js` holds 6,326 bytes. The layout
  loads it on every page, also on pages with no
  recorder.
- The today page carries about 8,900 bytes of inline
  script. The layout and the study strip add about 4,200
  bytes more. Inline script repeats on every navigation.
- Fonts load from Google Fonts. No content security
  policy header exists.
- Forms post and redirect. The baseline save and the
  recording upload are hand-written fetch calls. Every
  other action reloads the whole page and loses scroll
  position, open details, and timer presentation.

The hypothesis has three parts:

1. htmx 4 removes hand-written fetch and reload code
   for form interactions. The server keeps rendering
   HTML. No JSON API, no client router, and no
   duplicated types appear.
2. Basecoat replaces hand-written component CSS with
   a maintained design system. The warm editorial
   identity stays in design tokens and in the few
   app-specific components Basecoat does not cover.
3. A content delivery network serves every
   third-party asset wherever possible. No asset
   pipeline, no vendored file, and no generated file
   enters the repository or the build. The Basecoat
   bundle is precompiled with Tailwind CSS v4, so no
   runtime compiler and no arbitrary Tailwind
   utility is available; authored CSS covers tokens
   and app-specific components.

The alternatives stay on record:

- Keep the hand-written CSS and JavaScript. The cost is
  zero migration and full ownership of every component
  rule and interaction.
- Datastar. It unifies signals and server-sent events,
  but its Go SDK targets `net/http` while the Go
  surfaces run Fiber, and several conveniences sit in
  a paid tier that cannot ship in a public repository.
- A client framework such as Svelte. It duplicates
  routing, state, and types on the client for surfaces
  that are forms and lists.

## User Scenarios & Testing

### User Story 1 - Every action in place (Priority: P1)

Every form and action in the application updates its
region in place through htmx: availability, session
log and skip, manual log, baseline, enrollment, mock
setup, rating, skip and delete, settings, language,
recording share, revoke and delete, and the pieces
filter. Scroll position, open details, the study
strip, and running timers survive an action that does
not own them.

**Acceptance Scenarios**:

1. **Given** any page with a form, **When** the user
   submits it, **Then** the owning region re-renders
   without a page reload and the address bar stays
   correct where the state belongs in the address.
2. **Given** JavaScript disabled or htmx failed to
   load, **When** the user submits the same form,
   **Then** the plain form post and redirect still
   work with the same validation and the same result.
3. **Given** invalid input, **When** the user submits
   it through htmx, **Then** the region shows the same
   error the plain post shows today.

### User Story 2 - One design system everywhere (Priority: P1)

Every page uses Basecoat components with the
existing warm tokens. The hand-written style sheet
leaves the repository. App-specific visuals with no
Basecoat counterpart, such as the hero, the study
strip, preparation pins and tiles, and charts, move
to a small authored style sheet.

**Acceptance Scenarios**:

1. **Given** any page, **When** it renders, **Then**
   header, navigation, cards, panels, buttons, inputs,
   badges, and tables come from the design system and
   keep the current identity.
2. **Given** a phone viewport, **When** the user works
   through today, pieces, auditions, diary, and
   settings, **Then** every control stays usable by
   touch and keyboard, with visible focus.

### User Story 3 - Dark mode (Priority: P1)

The interface follows the system colour scheme by
default. A toggle in the header switches between light
and dark and the choice persists. No flash of the
wrong scheme appears on navigation.

**Acceptance Scenarios**:

1. **Given** a dark system scheme and no stored
   choice, **When** any page loads, **Then** it renders
   dark with readable contrast on every component,
   including charts, pins, and tiles.
2. **Given** the user toggles the scheme, **When** the
   user navigates or reloads, **Then** the chosen
   scheme persists with no flash.

### User Story 4 - A measured verdict (Priority: P2)

The migration reports numbers, not taste. The owner
reads the report and ratifies, extends, or rejects the
stack for Foedus and the Vigor cockpit.

**Acceptance Scenarios**:

1. **Given** the migration branch, **When** the report
   is written, **Then** it states asset bytes before
   and after per page, lines added and deleted, build
   steps added, and the interactions that still need
   hand-written JavaScript.

## Requirements

- **FR-001**: Every form and action works through htmx
  4 partial swaps and through plain form posts. Both
  paths share one handler and one validation.
- **FR-002**: The server answers an htmx request with
  the owning region fragment. It answers a plain post
  with the current redirect. An error answers with the
  region and the error in both modes.
- **FR-003**: Navigation links stay plain links. The
  server renders each page fast enough, and boosted
  navigation would endanger timer and recorder state.
- **FR-004**: Third-party assets load at runtime
  from a content delivery network wherever
  possible, in general: htmx 4, the Basecoat CSS
  and JavaScript, and the fonts. Each address pins
  an exact version. Subresource integrity applies
  where the network serves a stable hash.
  Preconnect hints cover the asset origins. No
  package manifest, lockfile, vendored file, or
  generated file enters the repository for these
  assets. Icons stay inline SVG.
- **FR-005**: No build step compiles third-party
  assets, in continuous integration or in the
  Docker build. Authored CSS and JavaScript stay
  in `static/` as repository code. A pinned
  content delivery network version has no
  Dependabot update; a bump is a manual change.
- **FR-006**: Fonts stay on the Google Fonts content
  delivery network. No font file enters the
  repository.
- **FR-007**: Dark mode follows the system scheme by
  default, toggles from the header, persists across
  navigation, and renders without a scheme flash.
- **FR-008**: `static/style.css` and inline script
  blocks leave the repository. Bespoke behaviour that
  htmx cannot express, such as timers, the study
  strip, and the recorder, lives in authored JavaScript
  modules that load only where they run.
- **FR-009**: Timers, the study strip, the recorder,
  preparation pins and tiles, and charts keep their
  current behaviour in both colour schemes.
- **FR-010**: Tests cover the htmx fragment response,
  the plain post redirect, and the error path for the
  migrated actions. Coverage stays at or above 90%.
- **FR-011**: A decision record captures the stack
  choice as proposed. The owner ratifies or rejects
  the fleet standard after the live migration report.

## Success Criteria

- **SC-001**: Every action completes without a page
  reload and works with JavaScript disabled.
- **SC-002**: No page asset total, HTML plus CSS plus
  JavaScript gzipped, grows against the measured
  baseline without a named reason in the report.
- **SC-003**: Third-party files stay out of the
  repository and out of the build. A clean checkout
  builds with no asset step. With the content
  delivery network unreachable, forms still post
  plainly and the markup stays usable without the
  design system.
- **SC-004**: Dark mode renders every page with
  readable contrast and no scheme flash.
- **SC-005**: The full local gate stays green: format,
  clippy, tests, coverage, prettier, and codespell.
- **SC-006**: The report names the remaining
  hand-written JavaScript and the estimated cost to
  migrate the other surfaces.

## Questions (ratified 2026-12-27)

- **Q-1**: Migration surface. The owner decided: the
  whole interface moves to htmx 4 and Basecoat in this
  cycle, not one pilot slice.
- **Q-2**: Asset supply. The owner decided, and
  corrected on the same day: third-party assets
  load from a content delivery network wherever
  possible, in general and not only for htmx and
  Basecoat. No package-manager pipeline serves
  them, and no generated or third-party file is
  committed.
- **Q-3**: Fonts. The owner decided: no self-hosting.
  Fonts stay on the Google Fonts content delivery
  network.
- **Q-4**: Dark mode. The owner decided: dark mode
  ships in this cycle.
- **Q-5**: Verdict gate. The owner approved: the
  migration merges only with the report in the pull
  request, and the fleet standard decision waits for
  the owner verdict on the live result.
