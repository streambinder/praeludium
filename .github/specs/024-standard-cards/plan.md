# Implementation Plan: Standard Piece and Audition Cards

**Branch**: `feat/024-standard-cards`

**Spec**: `.github/specs/024-standard-cards/spec.md`
(Status: Draft, sample before the owner)

## Summary

One component module, `app/src/components/cards.tsx`,
holds `PrepPin`, `AuditionChip`, `AuditionChips`,
`PieceCard`, and `AuditionCard`. Every route renders a
piece or an audition through these components. Lists
take the row frame in one divide-y card. Grids, the
strip, and control cards take the card frame with the
same density. No backend change. No new dependency. No
new i18n string.

## Technical Context

- App only: React, shadcn/ui Card and Badge, Tailwind.
- The generated client types stay the data contract.
  `Piece` and `Audition` drive the defaults. Title,
  preparation, and meta overrides cover the partial
  rows: diary entries, mock items, readiness rows,
  settings auditions.
- Drag reorder keeps its handlers and refs through the
  spread props and the forwarded ref on `AuditionCard`.

## Constitution Check

- One cycle, one pull request, one signed commit: spec,
  plan, tasks, and implementation together.
- No schema change, no migration, no data move.
- App gate in CI: typecheck, lint, test, build, bundle
  budget. Component tests cover the cards.
- The sample renders the real components with fake
  fixture data. The sample files leave before the pull
  request opens.

## Steps

1. **Sample.** Build the shared components. Render three
   pieces and three auditions in the compact list form,
   plus one plan-controls slot example. Screenshot
   mobile and desktop. The owner judges the sample.
2. **Rollout.** Replace every inventoried place. Delete
   the local identity layouts and the duplicate dots.
3. **Verify.** Component tests, the app gate, and
   screenshots of the home page, `/pieces`, `/diary`,
   `/auditions`, and an audition detail at mobile and
   desktop widths, on seeded local data.
4. **Pull request.** Push the branch, wait for green CI
   on the exact head, then open the pull request. The
   owner ratifies and merges.
