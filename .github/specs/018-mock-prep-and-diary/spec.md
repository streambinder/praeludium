# Feature Specification: Mock Ratings in Preparation and Diary (Voti mock nella preparazione e nel diario)

**Feature Branch**: `feat/018-mock-prep-and-diary`

**Created**: 2026-12-22

**Status**: Ratified 2026-12-22

**Input**: User description: «Le mock eseguite incidono sulla
percentuale di preparazione di un pezzo ad oggi? perché dovrebbero
(tra l'altro la mock dovrebbe comparire nella lista in pagina
diario pure).»

## Clarifications

### Session 2026-12-22

- Today a mock rating does not move the preparation percentage.
  `prep_score` reads study sessions only: 60% mean confidence of
  the recent ratings, 25% study volume, 15% recent activity,
  with decay after a week without study time. Mock ratings sit
  in `mock_items` and feed only the mock mean and history.
- A mock does count as a touch in the 14-day coverage rows, in
  readiness and in the diary statistics. The touch query does
  not require a rating and does not require the mock to belong
  to the same audition: a drawn but unplayed piece counts, and
  a mock for another audition counts for this one.
- The diary days list reads session days with study time only.
  A mock day with no study session has no diary row, and the
  day page shows sessions only. Mocks appear in the audition
  detail history and in the readiness page.
- The today plan reads its confidence and its days-since from
  sessions only, like the preparation score.

## Hypothesis Challenge

- Hypothesis: a mock rating is the closest measurement of
  audition readiness the application holds, one take under
  audition conditions, on the same 1 to 5 confidence scale as
  a session rating. A preparation percentage that ignores it
  ranks pieces by practice comfort and hides performance
  evidence; a diary that omits the mock day hides the most
  audition-like event of the week.
- Alternatives considered: (a) write a session row when a mock
  item is rated — rejected: a session row enters study minutes,
  streaks, hours charts, and the plan log, and a mock take is
  not study time; deleting the mock would leave orphan
  sessions; (b) let the latest mock rating override the
  confidence term — rejected: one take would erase the practice
  history, and the score would jump on every mock; (c) count
  the mock rating as one confidence observation among the
  recent ratings, with zero minutes — the proposal below;
  (d) show mocks in the diary as session rows — rejected: the
  mock is one event for one audition, with its own summary
  page; the diary links to it.
- Outcome: specify the mock rating as a zero-minute confidence
  observation in every preparation reading, and the mock as an
  event in the diary days list and day page.

## Functional Requirements

### Preparation

- FR-1: A rated mock item counts in the preparation score of
  its piece as one confidence observation on the mock date,
  with zero minutes. It weighs as one session rating in the
  recent-ratings mean. It adds no study volume.
- FR-2: The observation carries the audition of its mock. A
  piece-global reading counts every mock of the piece. A
  reading scoped to one audition counts only the mocks of
  that audition, beside the sessions inside the link scope.
- FR-3: Every preparation reading applies FR-1 and FR-2: the
  diary map tiles, the audition preparation means, the
  readiness weakest list, and the best-member choice of a
  mock launch.
- FR-4: The today plan reads the same evidence: the latest
  rated observation, session or mock, sets the confidence of
  a piece and of a choice pool.
- FR-5: An unrated mock item counts nowhere. Deleting a mock
  removes its observations, because the score reads the mock
  rows at render time and stores nothing.
- FR-6: The 14-day coverage touch requires a rated item in a
  mock of the same audition, or study time in the link scope.

### Diary

- FR-7: The diary days list holds every day with study time
  or with a mock that has at least one rated item, newest
  first, with the same pagination. A mock day row carries a
  mock badge with the mean rating; a day with both shows the
  study badges and the mock badge.
- FR-8: The day page shows the mocks of that day above the
  session cards: audition name, rated count, mean rating, and
  a link to the mock summary. A day with only a mock renders
  the mock card and no empty-session message.
- FR-9: Study statistics stay study statistics: minutes,
  hours charts, streaks, and session counts read sessions
  only. The tile title session count and minutes exclude mock
  observations.

## Success Criteria

- SC-1: Rating a piece in a mock moves its diary tile
  preparation by the confidence term, with no change to its
  study minutes.
- SC-2: A mock for one audition does not move the scoped
  preparation of the same piece in another audition.
- SC-3: The today plan confidence of a piece follows its
  latest rated observation, mock included.
- SC-4: The diary list shows the mock day with its badge, and
  the day page links to the mock summary.
- SC-5: Coverage counts only rated items of same-audition
  mocks as touches.
- SC-6: The full gate is green: fmt, clippy, test, coverage
  with the exact CI command, prettier on the locale files.

## Decisions

- D-1: No schema change and no session rows. The score reads
  rated mock items beside sessions at render time, merged by
  date into the observation list `prep_score` already takes.
- D-2: The mock observation has zero minutes and a `mock`
  marker note, so volume, minutes, and session counts can
  exclude it while confidence reads it.

## Questions (ratified 2026-12-22)

- Q-1: The weight of a mock rating. Proposal: one observation,
  equal to one session rating. The alternative is a double
  weight, because a take under audition conditions measures
  more than practice comfort.
- Q-2: Recency and decay. Proposal: a rated mock counts as
  recent activity and as the last played day for decay,
  because the piece was played; it never counts as study
  minutes. The alternative keeps recency and decay on study
  time only.
- Q-3: The diary surface. Proposal: days list and day page
  only. The alternative adds mock entries to the piece page
  session list too.

## Assumptions

- Mock ratings and session confidence share the 1 to 5 scale
  and the same meaning, as both forms label the rating as the
  user's own evaluation.
- A mock in progress with rated items is evidence already; its
  rated items count before the mock completes.
