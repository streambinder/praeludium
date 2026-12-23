# Implementation Plan: Choice Cluster Tile Display

**Branch**: `feat/019-cluster-tile-display`

**Spec**: `.github/specs/019-cluster-tile-display/spec.md`
(Status: Ratified 2026-12-23)

## Summary

The merged cluster tile in `prep_tiles_for` picks a leader
when one member holds the unique highest preparation above
zero: the label becomes the leader, the link target follows,
and a new `Hidden` tile field counts the other members.
Without a leader the labels join by newline. Templates render
the label with preserved line breaks and a hidden chip beside
the choice badge; CSS gives level 3 and 4 badges a solid
light background. One new locale key in all six locales.

## Technical Context

- Rust, axum, MiniJinja templates, plain CSS. No schema
  change, no new dependency.
- The merge already computes every member tile; the leader
  choice is a pure function of member preparation scores.

## Constitution Check

- One signed commit, branch CI green before the PR, rebase
  merge on the user go-ahead.
- Generic rule over member scores; no piece-specific code.
- Tests beside the code, coverage gate at 90%.

## Design

1. `PrepTile` gains `Hidden` (i64, default 0).
2. In the cluster merge, find the unique maximum `prep`
   above zero. Leader: label and piece identifier from the leader,
   `Hidden` = members - 1. No leader: labels joined with
   `\n`, piece identifier of the first member, `Hidden` = 0.
3. The tooltip title keeps every member label.
4. `diary.html` and `audition_detail.html` tile markup gains
   the hidden chip; the label span preserves line breaks.
5. CSS: `.ptile.lv3 .ptile-badge` and `.lv4` get a solid
   cream background, dark text, stronger border.
6. Locale key `prepmap.hidden` in de, en, es, fr, it, pt.
