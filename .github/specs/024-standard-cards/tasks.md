# Tasks: Standard Piece and Audition Cards

**Feature Branch**: `feat/024-standard-cards`

**Spec**: `.github/specs/024-standard-cards/spec.md`
(Status: Draft, sample approved 2026-12-29, rollout done)

## Phase 1 - Sample

- [x] T001 Inventory of every piece and audition card,
      row, and chip, with file and line
- [x] T002 Shared components in
      `app/src/components/cards.tsx`: pin, chip, piece
      card, audition card, slots, row and card frames
- [x] T003 Sample with fake fixture data: three pieces,
      three auditions, one plan-controls slot example
- [x] T004 Screenshots at mobile and desktop widths
- [x] T005 Owner judgement on the sample and on Q-1
      to Q-4

## Phase 2 - Rollout

- [x] T006 Pieces, auditions, and audition detail on
      the shared cards; drag reorder intact
- [x] T007 Today: plan, baseline, strip, done and
      skipped, readiness summary
- [x] T008 Diary and diary day: filter chips, day list,
      entries, skipped, mock cards
- [x] T009 Piece detail chips, readiness rows, mock
      run items, settings priorities
- [x] T010 Delete the local identity layouts and the
      duplicate preparation dots

## Phase 3 - Verify and Ship

- [x] T011 Component tests for both cards and the chip;
      existing tests green
- [x] T012 App gate green: typecheck, lint, test, build
- [x] T013 Screenshots of the five surfaces at mobile
      and desktop widths on seeded local data
- [x] T014 Remove the sample files, squash to one
      signed commit, push, green CI on the exact head,
      open the pull request for ratification
