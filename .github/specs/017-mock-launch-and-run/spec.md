# Feature Specification: Mock Launch Choices and Run History (Scelte di lancio della simulata e storico nella vista pezzo)

**Feature Branch**: `feat/017-mock-launch-and-run`

**Created**: 2026-12-22

**Status**: Ratified 2026-12-22

**Input**: User description, after a first mock run for an audition:
«View di lancio mock: no max pezzi by default ma check per tutti
(default) o solo sample di X randomici; check solo migliore cluster
opzionali o tutti. Vista pezzo mock: nella vista pezzo bisogna fare
vedere (compressi) i passati anche già eseguiti (sotto magari);
nella vista pezzo bisogna marcare gli opzionali. A parte, correzione
pezzi: per Hindemith, nei movimenti va messo solo x movimento, non
titoli strani.»

## Clarifications

### Session 2026-12-22

- The launch view today (`templates/mock_setup.html`) holds one
  number field, `count`, with `min=1`, `max` set to the pool size,
  and the pool size as its default value. The handler clamps the
  count to the pool, shuffles the pool, and truncates it.
- The mock pool today (`App::mock_pool`) holds every linked piece
  of the audition, restricted to one round when a round is chosen.
  It does not read the `optional` flag or the `cluster` name of a
  link, so every member of a choice cluster enters the mock.
- The catalogue holds one audition with 20 linked pieces: 16
  mandatory singles and one choice cluster of 4. A mock over the
  whole pool asks for all 4 cluster members. A mock with only the
  best cluster member asks for 17 pieces. The readiness of the
  same audition already counts 17 units (cycle 012).
- The run view today (`templates/mock_run.html`) shows only the
  current piece. Rated pieces disappear until the final summary.
  No item carries the optional marker, although other views mark
  optional links with the `link.optional` badge («A scelta»).
- The five Hindemith pieces (seed IDs 41 to 45) carry the movement
  titles «I mov. Lebhaft», «II mov. Sehr langsam», «III mov. Sehr
  lebhaft», «IV mov. Ruhig und gemessen», and «V mov. Lebhaft».
  The seed application overwrites the movement on startup, so a
  seed change reaches the live catalogue at the next deploy.
- The site has six locales. New labels need locale keys in all six.

## Hypothesis Challenge

- Hypothesis: the launch form and the run view hide two facts the
  user needs during a mock: which pieces the draw can contain, and
  which pieces the run already covered. Evidence: (1) the user
  report after the first real mock run; (2) the code: the count
  field defaults to the whole pool with no cluster choice, and the
  run template renders no rated item and no optional badge;
  (3) the pool numbers: the whole-pool default asks for 4 members
  of one choice cluster, a load no audition asks for.
- Alternatives considered: (a) keep the count field and only lower
  its default — rejected: the request removes the max-pieces field
  as the default control and names an all-or-sample choice;
  (b) draw the sample first and collapse clusters after — rejected:
  the sample could hold several members of one cluster, or none,
  and the best-member choice would stop meaning one per cluster;
  (c) define the best member by the latest session or the highest
  single confidence — rejected: cycle 012 already defines the best
  member by the preparation score, and one definition must serve
  the whole application; (d) show every item of the run, future
  pieces included — rejected: the draw stays unknown until each
  piece comes up; only rated pieces show; (e) show rated pieces
  as full cards with audio — rejected: the request asks for a
  compressed list, and the final summary already holds the audio.
- Outcome: specify the launch choices, the compressed history, the
  optional marker, and the Hindemith movement correction as one
  cycle, subject to the questions below.

## Functional Requirements

### Launch view

- FR-1: The launch view holds no max-pieces field as its default
  control. It holds a choice between all pieces and a random
  sample. All pieces is the default.
- FR-2: The sample choice holds a number field for the sample
  size X. The field has no `max` attribute: the pool size depends
  on the round and on the cluster choice, so the server clamps X
  to the pool. An X below 1, or an unreadable X, counts as 1.
- FR-3: The launch view holds a checkbox for the choice clusters:
  only the best member of each optional cluster, or every member.
- FR-4: The pool builds in a fixed order: round filter first,
  cluster choice second, random sample last. The sample draws
  without replacement, and the order of the mock stays random.
- FR-5: The best member of a cluster is the member with the
  highest preparation score, read through the segment scope of
  its link, as in the readiness weakest list (cycle 012). A tie
  goes to the first member in catalogue order. A cluster of one
  member keeps that member. Mandatory pieces always enter.
- FR-6: The round choice and the record-take checkbox keep their
  current behavior. An empty pool still fails with the current
  error.

### Run view

- FR-7: Below the current piece, the run view lists the pieces
  already played and rated, in execution order, one compressed
  row per piece: position, title, movement when present, the
  optional badge when the link is optional, the rating, and the
  note when present. No audio player sits in the compressed list.
  Future pieces never show.
- FR-8: The current piece carries the `link.optional` badge when
  its link to the audition is optional.
- FR-9: The final summary marks optional pieces with the same
  badge. Its cards, audio players, and delete action stay as
  they are.
- FR-10: Rating stays final, one take per piece. No schema
  change: the optional flag already sits on the link.

### Hindemith movements

- FR-11: The five Hindemith seed pieces carry the movements
  «I movimento», «II movimento», «III movimento», «IV movimento»,
  and «V movimento», with no tempo title. No other piece changes.

## Success Criteria

- SC-1: On the live launch view, all pieces is the selected
  choice, the sample size field sits under the sample choice, and
  no field carries a `max` attribute.
- SC-2: A mock launched with all pieces and the best-member
  checkbox checked holds one member per choice cluster and every
  mandatory piece. The same launch with the checkbox unchecked
  holds every cluster member.
- SC-3: A mock launched as a sample of X holds X pieces, or the
  whole pool when X exceeds the pool, with no piece repeated.
- SC-4: During a live run, each rated piece appears below the
  current piece in one compressed row, in execution order, and
  no future piece title appears on the page.
- SC-5: An optional piece shows the «A scelta» badge as the
  current piece, in the compressed history, and in the final
  summary. A mandatory piece shows no badge.
- SC-6: The five Hindemith pieces show «I movimento» to
  «V movimento» on the live catalogue after the deploy.
- SC-7: The full gate is green: fmt, clippy, test, coverage with
  the exact CI command, prettier on the locale files.

## Decisions

- D-1: The all-or-sample choice is two radio inputs
  (`mode=all`, `mode=sample`), because the two modes exclude each
  other. The sample size field enables only under the sample
  radio; the server reads the size only in sample mode.
- D-2: The cluster checkbox posts `best_only=1` when checked.
  The server collapses each optional cluster to its best member
  only then.
- D-3: The best-member score reuses the readiness definition:
  `prep_score` over the sessions inside the link segment scope.
  No new scoring rule enters the application.
- D-4: The compressed history reuses the existing stat-row
  styling. It adds no new card layout.
- D-5: The Hindemith correction rides in this cycle and this
  pull request. The seed overwrite carries it to the live
  catalogue at deploy, with the database backup the deploy
  already takes.

## Questions (ratified 2026-12-22)

- Q-1: The cluster checkbox default. Proposal: checked, so the
  default mock holds the best member of each choice cluster and
  every mandatory piece (17 pieces on the 20-piece audition).
  Unchecking it asks for every cluster member.
- Q-2: The sample size default. Proposal: 5, a short mock. The
  field stays editable, with no maximum.
- Q-3: The compressed history content. Proposal: position, title,
  movement, optional badge, rating, and note, in execution order,
  below the current piece, with no audio. The final summary
  keeps the audio and gains the optional badge.
- Q-4: The Hindemith movements read «I movimento» to
  «V movimento», in this same pull request. Proposal: yes to
  both.

## Assumptions

- The first mock run of 2026-12-22 is the evidence base. No mock
  data migrates: existing mocks keep their items, and the history
  and badge read from the current links.
- A piece that is optional in one audition and mandatory in
  another reads its marker from the link of the mock audition.
