# Implementation Plan: Skip a Piece in a Mock

**Branch**: `feat/020-mock-skip-piece`

**Spec**: `.github/specs/020-mock-skip-piece/spec.md`
(Status: Ratified 2026-12-25)

## Summary

A skipped mock item carries the note marker `skipped` and
`confidence = 0`, as study sessions already do. Every
consumer that gates on `confidence > 0` then excludes the
item with no change: preparation observations, latest
confidence, last practice date, coverage, diary, and mean.
The run page, the progress counts, and the day card learn
the skipped state. A new skip endpoint marks the current
item during the run and a rated item from the played
history or the summary, clearing its rating and note. No
schema change, no new dependency.

## Technical Context

- Rust, axum, MiniJinja templates, plain CSS.
- The marker constant `NOTE_SKIPPED` exists in `src/db.rs`.
- All six locales gain the skip labels.

## Constitution Check

- One signed commit, branch CI green before the PR, rebase
  merge on the user go-ahead.
- No schema change, so no decision record and no manual
  migration on the live database.
- Tests beside the code and in the route suite, coverage
  gate at 90%.

## Design

1. `MockItem` gains `Skipped`, derived from the note
   marker; the exposed note clears for a skipped item.
   `Mock` gains `Skipped`, the count of skipped items.
2. `POST /auditions/{id}/mock/{mockID}/skip` takes
   `item_id` and sets `confidence = 0`, `note = 'skipped'`
   on that item of that mock. The rating endpoint refuses a
   skipped item, so a crafted form cannot rate it.
3. The run page picks the current item as the first item
   with no rating and no skip mark. The played history
   lists rated and skipped items. The last-step flag reads
   the pending count.
4. Progress renders rated over non-skipped items, with a
   skipped count beside it, on the run page, the audition
   history, the readiness history, and the diary day card.
   The day card query counts non-skipped items as the total
   and sums rated confidence only.
5. The current panel, each played row, and each summary
   card offer the skip button while the item is not
   skipped. Skipped rows and cards show the skipped badge
   in place of the rating badge.
6. Locale keys `mock.skip`, `mock.mark_skipped`,
   `mock.skipped`, and `mock.skipped_count` in de, en, es,
   fr, it, pt. The summary button uses `mock.mark_skipped`;
   the run buttons use `mock.skip`.
