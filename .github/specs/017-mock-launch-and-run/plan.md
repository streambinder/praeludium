# Implementation Plan: Mock Launch Choices and Run History

**Feature Branch**: `feat/017-mock-launch-and-run`

**Spec**: `.github/specs/017-mock-launch-and-run/spec.md`
(Status: Ratified 2026-12-22)

## Phase 1: Pool and launch form

- Extend `App::mock_pool` in `src/mocks.rs` with a `best_only`
  flag. Without the flag, the pool keeps its current behavior:
  linked pieces, round filter, no cluster reading. With the flag,
  load the audition pieces with `list_pieces`, keep the round
  pool members, group them with
  `prepmap::readiness_unit_groups`, score each member with
  `prepmap::prep_score` over the sessions inside its link segment
  scope (the `readiness_weakest` pattern), and collapse each
  group with `prepmap::readiness_units`. The pool then holds the
  unit piece IDs.
- Rework `templates/mock_setup.html`: two radio inputs named
  `mode` (`all` checked, `sample`), the sample size number field
  under the sample radio (`min=1`, no `max`, default per Q-2),
  a `best_only` checkbox (default per Q-1), the round select and
  the record checkbox unchanged. A small inline script enables
  the size field only while the sample radio is checked; the
  form stays usable without the script, because the server reads
  the size only in sample mode.
- Update `handle_mock_create` in `src/handlers.rs`: read `mode`
  and `best_only` from the form, build the pool in the FR-4
  order, and truncate only in sample mode, with the size clamped
  to the pool. Drop `PoolCount` from `MockSetupData` and the pool
  query from `handle_mock_setup`; an empty pool still fails at
  creation with the current error.
- Add the locale keys `mock.all_pieces`, `mock.sample`,
  `mock.sample_count`, and `mock.best_only` next to `mock.count`
  in all six locale files. Remove `mock.count` when no template
  reads it.

## Phase 2: Run history and optional marker

- Add an `Optional` field to `MockItem` in `src/mocks.rs`, read
  from `COALESCE(pc.optional, 0)` in the existing link join.
- Add a `Past` list to `MockRunData` in `src/handlers.rs`: the
  rated items of the mock, in position order.
- Update `templates/mock_run.html`: the `link.optional` badge
  next to the current piece movement row, a compressed history
  section below the current panel (one stat row per past item:
  position, title, movement, badge, rating, note), and the badge
  in the final summary cards. The history section hides while no
  piece is rated.
- Add the locale key `mock.played` for the history heading in
  all six locale files.

## Phase 3: Hindemith movements

- Set the movements of seed pieces 41 to 45 in
  `src/seed_data.rs` to «I movimento», «II movimento»,
  «III movimento», «IV movimento», and «V movimento». The seed
  overwrite updates the live rows at deploy; no migration runs.

## Phase 4: Tests

- Unit tests in `src/mocks.rs`: `best_only` collapses a cluster
  to its best-prepared member, keeps mandatory pieces, keeps a
  single-member cluster, and breaks a tie to the first member;
  the round filter still applies before the collapse;
  `mock_by_id` stamps the optional flag from the link.
- Integration tests in `tests/routes.rs`: the setup page shows
  the all radio checked, the sample field without `max`, and the
  cluster checkbox at its ratified default; a sample launch
  holds the requested count; an all launch with `best_only`
  holds one cluster member; a run page after one rating shows
  the rated piece in the history and no future title; an optional
  current piece shows the badge; the seed catalogue carries the
  five Hindemith movements.
- Update the existing mock tests to the new form fields
  (`mode=sample&count=1` where a count was posted).
- Full gate, exact CI commands from `.github/workflows/push.yml`:
  `cargo fmt --check`, `cargo clippy --all-targets --locked --
-D warnings`, `cargo test --locked`, `cargo llvm-cov --locked
--fail-under-lines 90`, prettier on the changed locale files
  (never on templates), codespell on the authored text.
  Super-linter runs on the PR.

## Phase 5: Deploy and verify

- Push the branch, wait for branch CI green on the exact head,
  then open one PR holding exactly one signed commit (spec, plan,
  tasks, implementation together, per the one-PR rule).
- Merge on the user's go-ahead (rebase merge). Watch the master
  run: lint, rust, Docker, deploy (the deploy job runs the DB
  backup before pulling the image; the seed overwrite then
  updates the Hindemith movements).
- Verify live SC-1 to SC-6 from the served pages: launch
  defaults, a best-only launch count, a sample launch count, the
  history rows during a run, the optional badge, and the
  Hindemith movements. A mock created only for verification gets
  deleted through the UI after the check.
- Converge: check the task boxes and set the spec Status to
  Complete in `.github/specs/017-mock-launch-and-run/{spec,tasks}.md`,
  one PR, one signed commit, on the user's go-ahead.

## Commit plan

- One cycle, one PR, one commit. Work on the branch with as many
  commits as needed, squash to one signed commit before opening
  the PR; a fix amends that commit.
