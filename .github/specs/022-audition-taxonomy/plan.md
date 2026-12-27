# Implementation Plan: Audition Taxonomy and Per-User Priority

**Branch**: `feat/022-audition-taxonomy`

**Spec**: `.github/specs/022-audition-taxonomy/spec.md`
(Status: Ratified 2026-12-27)

## Summary

Three seed tables hold the taxonomy: `theaters`,
`instruments`, and `roles`. The `auditions` table links
one theater, one instrument, one role, and an optional
obligation role. It drops the free-text `name`, the
duplicated `city`, and the personal `weight`. The
display name derives from the joined taxonomy in one
function. The priority weight moves to `enrollments`
with default 3, so the seed step overwrites no user
priority and a reorder survives a restart.

The code-side migration creates only the canonical
schema. The live database migrates by hand before the
merge: the deploy on the default branch restarts the
service, and the new seed step needs the new columns.
The migration proposal rides in the pull request
report, outside the repository, as a one-off operation.

## Technical Context

- Rust, axum, MiniJinja templates, SQLite. No new
  dependency.
- Every audition read joins the taxonomy and the
  current user enrollment. One scan function builds the
  read model and the derived name. The weight reads
  zero for an unenrolled audition.
- The plan paths already consume enrolled upcoming
  auditions only. The score inputs keep their shape.
- The reorder writes enrollment weights for enrolled
  upcoming auditions only. The auditions page renders
  the drag handle and the priority badge for enrolled
  rows only.
- The seed gains three tables in foreign-key order,
  before auditions. The report and the read-only
  comparison cover them with the existing pattern.
- Piece search matches the taxonomy columns through
  the piece-audition link.

## Constitution Check

- One signed commit, branch CI green before the pull
  request, rebase merge on the owner go-ahead.
- The schema change carries decision record 0006 and a
  manual migration path with backup and verification,
  per the data compatibility constraint.
- Tests beside the code and in the route suite,
  coverage gate at 90%.
- The specification, the plan, the tasks, and the
  implementation land in one pull request.

## Design

1. `migrate` creates `theaters`, `instruments`, and
   `roles` before `auditions`. The auditions table
   holds the taxonomy links, the obligation link, the
   date, and the creation stamp. A check refuses an
   obligation equal to the role. A unique index covers
   the taxonomy links, the obligation coalesced to
   zero, and the date.
2. `enrollments` gains `weight` with default 3. The
   enrollment toggle needs no change: the insert takes
   the default.
3. `derived_audition_name` builds the display name
   from the theater short name, the instrument, the
   role, and the obligation role. `scan_audition` reads
   the taxonomy columns in one fixed order for the
   list, the piece links, and the detail page.
4. Statistics and diary mock rows select the taxonomy
   columns and derive the same name. Piece search joins
   the taxonomy in its existence subquery.
5. The seed data holds five theaters, twenty-two
   instruments, four roles, and the six auditions with
   their taxonomy links and unchanged dates.
6. The detail template shows the canonical theater
   name and the city. The priority label renders for
   an enrolled audition only.
