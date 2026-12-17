# Implementation Plan: Strip Scroll Buttons and Card Drag Fix

**Feature Branch**: `feat/strip-buttons-016`

**Spec**: `.github/specs/016-strip-buttons/spec.md` (Status: Ratified 2026-12-17)

## Phase 1: Markup, styles, script, locales

- Add two `<button type="button">` elements inside `.strip-wrap` in
  `templates/strip_partial.html`, before the `.strip` div: the
  `<` button with `aria-label="{{ t("today.strip_prev") }}"` and
  the `>` button with `aria-label="{{ t("today.strip_next") }}"`.
  Glyphs are `<` and `>` (escaped as `&lt;` and `&gt;`).
- Add `draggable="false"` to the card links in
  `templates/strip_partial.html`, in both the pool branch (one
  link per pool member) and the single-piece branch. No other
  links change.
- Style the buttons in `static/style.css`: absolute inside
  `.strip-wrap`, vertically centered, at the left and right edges,
  circular, above the cards and above the fade (`z-index` higher
  than the `::after` fade). Hidden unless the wrap carries the
  matching class (`has-prev` for the left button, `has-more` for
  the right button, the existing fade class). `display: none`
  when hidden, so hidden buttons never cover a card click. No
  transition under `prefers-reduced-motion`.
- Extend the inline script in `templates/strip_partial.html`:
  a `syncButtons` function (called on scroll, resize, and load)
  toggles `has-prev` when `scrollLeft > 4` and keeps `has-more`
  as the right-button condition (same expression as the fade).
  Click handlers on the two buttons scroll the strip by one
  visible width (`strip.clientWidth`) with
  `strip.scrollTo({ left, behavior: "smooth" })`, instant under
  `prefers-reduced-motion` (direct `scrollLeft` assignment). The drag code (6px threshold, click suppression)
  and the fade code stay unchanged.
- Add the locale keys `today.strip_prev` and `today.strip_next`
  next to `today.study_today` in all six locale files:
  it "Scorri a sinistra" / "Scorri a destra", en "Scroll left" /
  "Scroll right", de "Nach links scrollen" / "Nach rechts
  scrollen", es "Desplazar a la izquierda" / "Desplazar a la
  derecha", fr "Faire défiler vers la gauche" / "Faire défiler
  vers la droite", pt "Rolar para a esquerda" / "Rolar para a
  direita".

## Phase 2: Tests

- Integration test (markup level, following the 015 strip tests):
  the home page strip carries the two buttons with the
  `aria-label` values from the locale, and every strip card link
  carries `draggable="false"`.
- Integration test: the strip script contains the `has-prev`
  toggle and the button click handlers; the drag threshold and
  click-suppression code is unchanged.
- Full gate, exact CI commands from `.github/workflows/push.yml`:
  `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --all-targets`, `cargo llvm-cov --locked
--fail-under-lines 90`, prettier on the changed CSS and locale
  files (never on templates). Super-linter runs on the PR.

## Phase 3: Deploy and verify

- Push the branch, open one PR holding exactly one signed commit
  (spec, plan, tasks, implementation together, per the one-PR
  rule). CI green on the exact head.
- Merge on the user's go-ahead (rebase merge). Watch the master
  run: lint, rust, Docker, deploy (the deploy job runs the DB
  backup before pulling the image).
- Verify live SC-1 to SC-5 from the served home page and CSS
  (drag on a card, button visibility, button clicks, fade,
  strip count). The drag and button clicks need a browser or the
  user's own check.
- Converge: check the task boxes and set the spec Status to
  Complete in `.github/specs/016-strip-buttons/{spec,tasks}.md`,
  one PR, one signed commit, on the user's go-ahead. Converge
  015 too (its SC-2 gap is closed here).

## Commit plan

- One cycle, one PR, one commit. Work on the branch with as many
  commits as needed, squash to one signed commit before opening
  the PR; a fix amends that commit.
