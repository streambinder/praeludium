# Feature Specification: Audition Taxonomy and Per-User Priority

**Feature Branch**: `feat/022-audition-taxonomy`

**Created**: 2026-12-27

**Status**: Ratified 2026-12-27

**Input**: Normalize the audition record. Theaters,
instruments, and roles become seed tables. An audition
links one theater, one instrument, and one role, with an
optional obligation role. The priority weight moves from
the audition to the user enrollment.

## Investigation

The seed holds six auditions at five theaters. Every
audition asks the same instrument. The current schema
stores the audition as free text:

- `auditions.name` mixes theater and role in one string.
  Two rows carry the role in the name. One row carries
  the instrument and the role in the name. Three rows
  carry the theater only.
- The instrument and the role of those three rows exist
  only in the linked notice documents. No query can read
  them.
- `auditions.city` duplicates a fact of the theater.
  The application struct does not expose the column.
- `auditions.weight` is a personal priority in a
  canonical table. The seed step upserts the column at
  every start, so a reorder through the interface lasts
  only until the next restart. Decision 0002 states the
  rule: user customizations live in user-linked tables,
  never in a canonical table.
- The enrollment already gates the daily plan per user.
  The priority belongs to the same relationship.

The hypothesis has three parts:

1. Seed taxonomy tables make theater, instrument, and
   role queryable facts. The display name derives from
   the links, in one format everywhere.
2. The obligation is a property of the post in the
   notice, not of the role. The audition carries the
   obligation role. The roles table stays a small
   taxonomy with no combination rows.
3. The weight in `enrollments` persists across restarts
   and differs per user. An unenrolled audition carries
   no priority for the user.

The alternatives stay on record:

- Keep the free-text name and add instrument and role
  columns. The name keeps two sources of truth and the
  format keeps drifting per row.
- Put the obligation on the roles table as a
  self-reference. Every combination becomes a row, and
  one role loses its single identity.
- Seed every national opera foundation as a theater.
  Rows with no audition are speculative data. A theater
  onboards when an audition at that theater appears.

## User Scenarios & Testing

### User Story 1 - One derived name everywhere (Priority: P1)

Every audition reads in one format: theater short name,
instrument, and role, with the obligation role when the
post carries one. The audition detail page also shows
the canonical theater name and the city.

**Acceptance Scenarios**:

1. **Given** the seeded auditions, **When** any page
   lists them, **Then** each name reads
   `{short_name}: {instrument} ({role})`, or
   `{short_name}: {instrument} ({role}, obbligo {obligation})`
   with an obligation.
2. **Given** an audition detail page, **When** it
   renders, **Then** the canonical theater name and the
   city appear under the derived name.
3. **Given** a piece search, **When** the query matches
   a theater, a city, an instrument, or a role, **Then**
   the linked pieces match.

### User Story 2 - Priority belongs to the user (Priority: P1)

The priority weight lives in the enrollment. A reorder
persists across restarts. An unenrolled audition shows
no priority and no drag handle.

**Acceptance Scenarios**:

1. **Given** enrolled upcoming auditions, **When** the
   user reorders them and the application restarts,
   **Then** the order and the weights survive.
2. **Given** an unenrolled upcoming audition, **When**
   the auditions page renders, **Then** the card shows
   no priority badge and no drag handle, and a reorder
   leaves it untouched.
3. **Given** a new enrollment, **When** the user
   enrolls, **Then** the weight starts at 3, the middle
   of the 1-5 scale.
4. **Given** the daily plan, **When** it scores a
   piece, **Then** only enrolled upcoming auditions
   contribute weights, as today.

### User Story 3 - Taxonomy seed data (Priority: P2)

Theaters, instruments, and roles are seed tables with
explicit identifiers. The seed report and the read-only
comparison cover the new tables like every other table.

**Acceptance Scenarios**:

1. **Given** a fresh database, **When** the application
   opens it, **Then** the seed holds five theaters, the
   complete orchestral instrument list in English, and
   four roles.
2. **Given** a changed or deleted taxonomy row,
   **When** the seed applies again, **Then** the report
   names the overwrite and the row returns to the seed
   value.
3. **Given** an audition with the same theater,
   instrument, role, obligation, and date as an
   existing one, **When** the row inserts, **Then** the
   database refuses it. An obligation that names the
   role itself is refused too.

## Requirements

- **FR-001**: Three seed tables hold the taxonomy:
  `theaters` (canonical name, short name, city),
  `instruments` (English name), and `roles`. Names are
  unique. Identifiers use English with American
  spelling, as `enrollments` does.
- **FR-002**: `auditions` links `theater_id`,
  `instrument_id`, and `role_id`, all required, plus an
  optional `obligation_role_id`. The columns `name`,
  `city`, and `weight` leave the table. A check refuses
  an obligation equal to the role. A unique index on
  the taxonomy links, the obligation coalesced to zero,
  and the date identifies an audition.
- **FR-003**: `enrollments` gains `weight`, required,
  default 3. The seed never touches enrollments. The
  audition read model carries the current user weight,
  or zero when the user is not enrolled.
- **FR-004**: The display name derives from the joined
  taxonomy in one function. Every surface reads the
  derived name: lists, chips, diary, statistics, mocks,
  and search. The detail page shows the canonical
  theater name and the city.
- **FR-005**: The reorder writes enrollment weights for
  enrolled upcoming auditions only, in position order
  on the 1-5 scale. Past and unenrolled auditions keep
  their state.
- **FR-006**: The seed data holds the five current
  theaters with canonical names, the complete
  orchestral instrument list in English, and the four
  roles Spalla, Primo, Secondo, and Fila. Obligation
  combinations are not seed rows. A new theater
  onboards with the first audition at that theater.
- **FR-007**: The seed report and the read-only
  comparison cover the taxonomy tables. Tests cover
  the derived names, the constraints, the per-user
  weight, and the reorder scope. Coverage stays at or
  above 90%.
- **FR-008**: The code-side migration creates only the
  canonical schema. The live database migrates by hand,
  once, with a backup and verification queries, before
  the merge deploys the new code. A decision record
  captures the taxonomy and the weight move.

## Success Criteria

- **SC-001**: The six seeded auditions read with the
  derived names, obligations included, on every
  surface.
- **SC-002**: A reorder survives an application
  restart. The seed step overwrites no weight.
- **SC-003**: No query reads `auditions.name`,
  `auditions.city`, or `auditions.weight`. The columns
  do not exist in a fresh database.
- **SC-004**: The full local gate stays green: format,
  clippy, tests, coverage, prettier, and codespell.
- **SC-005**: The manual migration proposal carries a
  backup command, the table rebuild, and verification
  queries. The merge waits for the migration.

## Questions (ratified 2026-12-27)

- **Q-1**: Theater seed scope. The owner decided: only
  the current five theaters. New theaters onboard as
  auditions appear.
- **Q-2**: Instrument seed scope. The owner decided:
  the complete orchestral list, names in English.
- **Q-3**: Obligation placement. The owner approved
  the obligation role on the audition, not on the
  roles table. Schema identifiers are all English.
- **Q-4**: Derived name format. The owner decided:
  `{theater}: {instrument} ({role})`, with the short
  theater name in the derived name and the canonical
  name on the detail page.
- **Q-5**: Default weight at enrollment. The owner
  decided: 3.
