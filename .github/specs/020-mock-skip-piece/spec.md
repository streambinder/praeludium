# Feature Specification: Skip a Piece in a Mock

**Feature Branch**: `feat/020-mock-skip-piece`

**Created**: 2026-12-25

**Status**: Ratified 2026-12-25

**Input**: During a mock simulation the user can skip the
current piece and mark it as skipped, so the piece does not
affect the diary or the audition preparation. One existing
mock then gets two pieces marked as skipped after the fact.

## Investigation

The mock item state is one integer today. `confidence` is 0
while the item waits, and 1 to 5 after the rating. Every
consumer already gates on `confidence > 0`:

- Preparation observations (`mock_observations`), the latest
  confidence, and the last practice date read rated items
  only.
- The 14-day coverage in readiness and in the stats rows
  counts rated items only.
- The diary days list and the day page show a mock only
  when at least one item is rated, and the mean divides by
  the rated count.
- The mock mean and the rated count read rated items only.

Three surfaces do not gate, and a skipped state must fix
them:

- The run page picks the current item as the first item
  with `confidence = 0`, and the played history lists rated
  items only. A skipped item would stay current forever and
  never show in the history.
- The day page sums `SUM(mi.confidence)` over every item
  of the mock. A negative sentinel would corrupt the mean.
- Progress renders rated over total items everywhere. A
  skipped item inflates the total with no explanation.

The run page has no way past the current piece except the
rating form. A piece the user does not play must take a
rating to advance, and that rating then moves preparation
and the diary. The problem is real.

Study sessions already mark a skip with the note marker
`skipped` and zero minutes. The mock item note is free text
from the rating form today.

## User Scenarios & Testing

### User Story 1 - Skip the current piece (Priority: P1)

On the run page of a mock in progress, the user skips the
current piece. The mock advances to the next piece. The
skipped piece shows as skipped in the played history and in
the final summary, with no rating.

**Acceptance Scenarios**:

1. **Given** a mock in progress, **When** the user skips
   the current piece, **Then** the next piece becomes
   current and the skipped piece carries the skipped mark.
2. **Given** the last piece is current, **When** the user
   skips it, **Then** the mock completes and the summary
   shows the piece as skipped, outside the mean.

### User Story 2 - A skipped piece moves nothing (Priority: P1)

A skipped piece adds no preparation observation, no latest
confidence, no practice date, and no coverage touch. The
diary shows the mock only through its rated pieces. A mock
with every piece skipped leaves no diary entry.

**Acceptance Scenarios**:

1. **Given** a mock with rated and skipped pieces, **When**
   preparation, readiness, coverage, and the diary render,
   **Then** only the rated pieces count, and the mean
   divides by the rated count.
2. **Given** a mock with every piece skipped, **When** the
   diary renders, **Then** the mock does not appear.

### Edge Cases

- Skipping is final for the run, like the rating: the run
  never returns to a skipped piece.
- A recording taken on a piece that is then skipped stays
  attached to the item and renders in the summary.
- Progress counts rated pieces over the pieces that are not
  skipped, and the skipped count shows beside it (Q-3).

## Requirements

- **FR-001**: The run page offers a skip action for the
  current piece, beside the rating form, labelled "Salta"
  in Italian. On a completed mock the same action reads
  "Marca come saltato".
- **FR-002**: A skipped item keeps no rating and no
  preparation, diary, coverage, or mean effect.
- **FR-003**: The played history and the summary list
  skipped pieces with a skipped badge and no rating badge.
- **FR-004**: Progress and history rows show the skipped
  count when it is above zero (Q-3).
- **FR-005**: The skip state uses the representation of
  Q-1. A schema change needs a recorded decision and a
  migration path before implementation, per constitution.

## Success Criteria

- **SC-001**: A mock completes with skipped pieces and the
  summary marks them.
- **SC-002**: Preparation, coverage, and diary values are
  identical before and after a piece is skipped.
- **SC-003**: The full local gate stays green.

## Questions (ratified 2026-12-25)

- **Q-1**: Representation of the skipped state. Proposal:
  the note marker `skipped` with `confidence = 0`, as study
  sessions already do. No schema change, no manual
  migration on the live database, and every `confidence > 0`
  gate stays correct. The cost: the marker shares the note
  field, so a skipped item holds no free-text note.
  Alternatives: a `confidence = -1` sentinel, which the day
  page sum must then exclude; or a new `skipped` column,
  which needs a decision record and a manual `ALTER TABLE`
  on the live database before the merge deploys.
- **Q-2**: Retroactive marking. The existing mock to fix
  may hold ratings on the two pieces. Proposal: the summary
  and the played history also offer the skip action on a
  rated item. The action clears the rating and the note.
  Without it, an already rated piece cannot leave
  preparation and the diary. The alternative limits skip to
  the current piece, and the existing mock stays wrong.
- **Q-3**: Progress display. Proposal: progress reads rated
  over non-skipped pieces, with a separate skipped count
  beside it, on the run page, the audition history, the
  readiness history, and the diary day card. The
  alternative keeps rated over total pieces.
- **Q-4**: Undo. Proposal: no undo. A skipped piece stays
  skipped, as a rating stays final. The alternative adds an
  unskip action that returns the item to pending, which
  reopens a completed mock.
