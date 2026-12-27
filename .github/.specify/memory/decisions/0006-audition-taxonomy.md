# Audition Taxonomy Tables and Per-User Priority Weight

## Status

Accepted on 2026-12-27 by the owner.

## Context and Problem Statement

The audition record is free text. The name mixes
theater and role, the instrument and the role of some
rows exist only in the linked notice documents, and
the city duplicates a fact of the theater. No query
can read the taxonomy.

The priority weight sits in the canonical auditions
table. The seed step upserts the column at every
start, so a reorder through the interface lasts only
until the next restart. Decision 0002 states that
user customizations live in user-linked tables, never
in a canonical table. The enrollment already links
the user to the audition and gates the daily plan.

An obligation, such as a second chair with the duty
of the section, is a property of the post in the
notice. The same role at another theater carries no
obligation.

## Considered Options

1. Keep the free-text name and add instrument and
   role columns. The name keeps two sources of truth.
2. Taxonomy seed tables for theaters, instruments,
   and roles. The audition links the three, plus an
   optional obligation role on the audition itself.
   The display name derives from the links. The
   weight moves to the enrollment.
3. Taxonomy tables with the obligation as a
   self-reference on the roles table. Every
   combination becomes a role row, and one role loses
   its single identity.
4. Seed every national opera foundation as a
   theater. Rows with no audition are speculative
   data.

## Decision Outcome

Decided option: option 2.

Theaters seed with the canonical name, a short name
for the derived display name, and the city. Only the
current five theaters seed. A new theater onboards
with the first audition at that theater. Instruments
seed as the complete orchestral list with English
names. Roles seed as Spalla, Primo, Secondo, and
Fila. Obligation combinations are not role rows.

The derived name reads
`{short_name}: {instrument} ({role})`, with
`, obbligo {obligation}` inside the parentheses when
the post carries an obligation. The detail page
shows the canonical theater name and the city.

The enrollment weight defaults to 3. An unenrolled
audition carries no priority for the user. The
reorder writes enrollment weights for enrolled
upcoming auditions only.

The live database migrates by hand, once, with a
backup and verification queries, before the merge
deploys the new code. The code-side migration
creates only the canonical schema.

## Consequences

- Positive: theater, instrument, role, and obligation
  are queryable facts with one name format.
- Positive: a reorder persists across restarts, and
  the priority differs per user by construction.
- Positive: a new audition at a known theater is one
  seed row with taxonomy links.
- Negative: the live database needs a manual table
  rebuild before the merge. The deploy cannot precede
  the migration.
- Negative: weights of auditions with no enrollment
  have no owner and do not migrate.
- Neutral: the taxonomy foreign keys restrict
  deletion. A theater row leaves only after its
  auditions leave.
