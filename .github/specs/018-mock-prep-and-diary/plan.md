# Implementation Plan: Mock Ratings in Preparation and Diary

**Feature Branch**: `feat/018-mock-prep-and-diary`

**Spec**: `.github/specs/018-mock-prep-and-diary/spec.md`
(Status: Ratified 2026-12-22)

## Phase 1: Mock observations in the score

- Add `App::mock_observations(piece_id, audition_id)` in
  `src/mocks.rs`: rated items of the piece as zero-minute
  `PrepSession` rows with the mock date, the rating, and the
  `mock` marker note; `audition_id` restricts to one audition
  when present.
- Add a merge helper in `src/prepmap.rs` that folds the
  observations into the session list by date, newest first,
  stable for equal dates with the mock first.
- Read the merged list in `prep_tiles_for` (global, or scoped
  to the single selected audition), in `readiness_weakest`,
  and in `mock_pool` best-member scoring. Tile title minutes
  and session counts read the unmerged sessions.
- Per Q-2, `prep_aggregates` recent activity and
  `last_practiced_day` count a mock observation as played,
  never as minutes.
- Today plan: `score_piece_scopes` and `score_pool` read the
  latest rated observation across sessions and mocks of the
  auditions in scope; days-since follows Q-2.
- Coverage: `readiness_coverage` and `coverage_rows` require
  `confidence > 0` and the mock audition equal to the row
  audition.

## Phase 2: Diary surface

- Diary days query: union of study days and mock days with a
  rated item, grouped by date, with study minutes, study
  pieces, mock count, and mock mean per day; total-days count
  on the same union; pagination unchanged.
- `templates/diary.html`: mock badge on the day row with the
  mean rating.
- Day page: load the mocks of the date with audition names,
  rated counts, and means; render mock cards above the
  session cards, each linking to the mock summary.
- Locale keys for the mock badge and day card in all six
  locale files, reusing `mock.title` and `mock.mean` where
  they fit.

## Phase 3: Tests

- Unit tests: a mock observation moves the confidence term
  with zero minutes; recency and decay follow Q-2; a scoped
  reading excludes other-audition mocks; coverage ignores
  unrated and other-audition items.
- Integration tests: tile preparation changes after a mock
  rating; diary list shows the mock day and badge; day page
  links the mock; a mock-only day renders; today plan
  confidence follows a mock rating.
- Full gate, exact CI commands from `.github/workflows/push.yml`:
  `cargo fmt --check`, `cargo clippy --all-targets --locked --
-D warnings`, `cargo test --locked`, `cargo llvm-cov --locked
--fail-under-lines 90`, prettier on the changed locale and
  Markdown files, codespell with the repository configuration.
  Super-linter runs on the PR.

## Phase 4: Deploy and verify

- Push the branch, wait for branch CI green on the exact head,
  then open one PR holding exactly one signed commit.
- Merge on the user's go-ahead (rebase merge). Watch the
  master run: lint, rust, Docker, deploy with DB backup.
- Verify live SC-1 to SC-5 from the served pages; delete any
  verification mock through the UI.
- Converge: check the task boxes and set the spec Status to
  Complete, one PR, one signed commit, on the user's go-ahead.

## Commit plan

- One cycle, one PR, one commit. Work on the branch with as
  many commits as needed, squash to one signed commit before
  opening the PR; a fix amends that commit.
