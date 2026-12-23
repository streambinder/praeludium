# Feature Specification: Choice Cluster Tile Display

**Feature Branch**: `feat/019-cluster-tile-display`

**Created**: 2026-12-23

**Status**: Ratified 2026-12-23

**Input**: The merged choice-cluster tile on the preparation
grid lists every member joined by slashes, which is hard to
read, and the choice badge has weak contrast on the dark
green of a well-prepared tile.

## User Scenarios & Testing

### User Story 1 - The leading member stands out (Priority: P1)

On a grid scoped to one audition, a choice cluster with one
member more prepared than the others shows that member alone,
with a chip counting the hidden members. The tile links to
the leading member.

**Acceptance Scenarios**:

1. **Given** a cluster whose members have different
   preparation, **When** the grid renders, **Then** the tile
   label is the most prepared member and a chip reads
   "+ N hidden" for the remaining members.
2. **Given** a cluster with no leading member, **When** the
   grid renders, **Then** every member shows, one per line,
   with no slash separators and no hidden chip.

### User Story 2 - Badge contrast on dark tiles (Priority: P1)

The choice badge and the hidden chip stay readable on the
dark green levels of a well-prepared tile.

**Acceptance Scenarios**:

1. **Given** a cluster tile at preparation level 3 or 4,
   **When** the grid renders, **Then** its badges use a solid
   light background with dark text.

### Edge Cases

- A tie for the highest preparation, including every member
  at zero, has no leading member: all members show.
- The tooltip keeps naming every member of the cluster.
- Unclustered optional tiles keep their single label and
  badge, with no hidden chip.

## Requirements

- **FR-001**: The leading member is the unique member with
  the highest preparation score, above zero. Any tie means
  no leader.
- **FR-002**: With a leader, the tile label is the leader,
  the tile links to the leader, and a chip counts the hidden
  members in every locale.
- **FR-003**: Without a leader, member labels join by
  newline and render one per line.
- **FR-004**: Level 3 and 4 tile badges use a solid light
  background and dark text.
- **FR-005**: Tile level, preparation, difficulty, sessions,
  and minutes keep their merged values.

## Success Criteria

- **SC-001**: A cluster with a leader shows one label and
  the hidden count.
- **SC-002**: A tied cluster shows every member on its own
  line.
- **SC-003**: Badges on dark tiles render with the solid
  light style.
- **SC-004**: The full local gate stays green.

## Questions (ratified 2026-12-23)

- **Q-1**: Leader definition. Proposal: unique highest
  preparation above zero; any tie shows everyone. The
  alternative, first member wins ties, hides members before
  any evidence separates them.
