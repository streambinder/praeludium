# Feature Specification: Standard Piece and Audition Cards

**Feature Branch**: `feat/024-standard-cards`

**Created**: 2026-12-29

**Status**: Ratified by the owner on 2026-12-29.
The owner judged samples v1 to v11 on 2026-12-29,
ordering the changes recorded as FR-009 to FR-021,
approved sample v12 for the rollout and the pull
request, and ordered the merge on 2026-12-29. Q-2,
Q-3, and Q-4 take the sample defaults the approval
carried: the standard plan title, divide-y audition
lists inside the three audition blocks, and the pin
and enrolled badge on Settings priorities and the
readiness summary.

**Input**: Standardize the piece card and the audition
card across the whole site. Show each card in the same
way on the home page, on `/pieces`, and on `/diary`. In
a list, show each card compact, as the pieces on
`/pieces` show today.

## Investigation

Measured on master `8581d9f`, 2026-12-29. No shared
piece or audition card exists. Each route renders its
own identity block. The preparation dot alone has four
implementations: `Pieces.tsx:23` (button with tooltip),
`Today.tsx:138`, `Diary.tsx:28`, `DiaryDay.tsx:23`, and
`PieceDetail.tsx:28` (static spans, one larger).

### Inventory

| Place                             | Form today                                            | Divergence                                         |
| --------------------------------- | ----------------------------------------------------- | -------------------------------------------------- |
| `Pieces.tsx:73` PieceRow          | compact row, divide-y list                            | the reference form                                 |
| `Today.tsx:402` PlanCard          | card p-4/5, rank, display title 2xl/lg, pin top-right | title scale, pin place, no percent                 |
| `Today.tsx:1032` BaselineCard     | card p-4, display title lg                            | no pin, no percent                                 |
| `Today.tsx:1092` ReadinessSummary | link rows, progress bar                               | audition without pin, percent lg                   |
| `Today.tsx:1123` StudyStrip       | strip cards p-4, display title base                   | no pin, no percent                                 |
| `Today.tsx:1292` DoneCard         | card p-4, display title base, badge with dot          | dot inside badge, no percent                       |
| `Today.tsx:154` AuditionChips     | outline badges with static dot                        | past state missing                                 |
| `Diary.tsx:206` filter chips      | badges in links, static dot                           | selected and past states                           |
| `Diary.tsx:40` PrepMap            | treemap tiles                                         | a chart, not a card                                |
| `Diary.tsx:398` day cards         | card, content p-5                                     | a day, not a piece or audition                     |
| `DiaryDay.tsx:158` mock cards     | card, content p-5                                     | a mock, compact padding only                       |
| `DiaryDay.tsx:182` entry cards    | card, content p-5, strong title                       | no kind, no percent                                |
| `DiaryDay.tsx:232` skipped cards  | card, content p-5, opacity                            | percent missing, dot right                         |
| `Auditions.tsx:202` renderRow     | card p-4, drag handle                                 | pin and percent stacked right, percent xs          |
| `AuditionDetail.tsx:43` PieceCard | card p-4                                              | percent lg, no next date                           |
| `AuditionDetail.tsx:103` PoolCard | nested cards p-3, space-y-3                           | cluster leader and subcards                        |
| `AuditionDetail.tsx:163` PrepMap  | treemap tiles                                         | a chart, not a card                                |
| `AuditionDetail.tsx:275` header   | page head with pin                                    | a page head, not a card                            |
| `PieceDetail.tsx:109` header      | page head, dot, audition badges                       | chip variant with round, note, segments            |
| `Readiness.tsx:42` BarRow         | bar rows for coverage, mocks, weakest                 | weakest pieces and coverage lack the card identity |
| `MockRun.tsx:187` current item    | card header, display title                            | no preparation data in the item                    |
| `MockRun.tsx:236` played rows     | border rows                                           | compact rows, own layout                           |
| `MockRun.tsx:274` done items      | bordered articles p-4                                 | own layout                                         |
| `Settings.tsx:286` priority rows  | border rows                                           | audition without pin or percent                    |

Select options, score prose, and chart labels name a
piece or an audition. They are form controls and prose,
not cards. They stay as they are.

The hypothesis holds: the divergence is presentational,
not data-driven. One identity block with slots covers
every place. The data gaps are named: a mock item and a
readiness row carry no preparation level, so the pin
cannot show there. The dot is the only preparation
figure on a card (FR-010).

## Requirements

- **FR-001**: One `PieceCard` and one `AuditionCard` in
  `app/src/components/cards.tsx`, on the shadcn/ui Card
  and Badge primitives. No route keeps a local identity
  layout for a piece or an audition.
- **FR-002**: The identity block follows the `/pieces`
  row density. Piece, three lines: title link and
  preparation dot; kind chip, movement, excerpt, note;
  audition chips. Audition: theater and role as the
  title link, preparation dot; state, city and
  instrument badges and the date.
- **FR-003**: Context extras enter through slots:
  `leading` (rank, drag handle), `titleBadges`,
  `badges`, `meta`, `actions`, and `children` (plan
  controls, session lines, rating forms). A slot never
  redesigns the identity block.
- **FR-004**: `frame="row"` renders a list item for a
  divide-y list. `frame="card"` renders a standalone
  card. Both use the `px-4 py-3` density of `/pieces`.
  Lists use the row frame: pieces, auditions, diary
  days, diary entries, audition pieces, mock items,
  settings priorities.
- **FR-005**: Behaviour stays identical: links, drag
  reorder with keyboard support, strip scroll and
  buttons, cluster leader logic, pin tooltips, and the
  existing i18n keys. One new string: the past-audition
  count chip, in all six locales.
- **FR-006**: The audition chip inside a piece card and
  the diary filter chip come from the same family:
  `AuditionChip`, with past, selected, and inert-pin
  states. The pin inside a link is inert.
- **FR-007**: A past audition card dims. The
  no-active-audition badge goes: the chips row carries
  the state, and a piece with only past auditions shows
  only the past count chip.
- **FR-008**: The preparation map tiles stay a chart.
  Page heads stay page heads. Both use the shared pin
  and chip where they show one.

- **FR-009**: The audition chip is standard in the
  whole app: audition name and preparation dot. An
  enrolled upcoming audition carries a filled chip with
  a primary border. A future audition without
  enrollment stays outline and muted.
- **FR-010**: No preparation percent on a card, piece
  or audition. The preparation dot sits right of the
  title, aligned with the title line. The percent stays
  in the dot label. The next audition date leaves the
  piece card; the chips name the auditions, and the
  audition card carries the date.
- **FR-011**: Superseded by FR-013.
- **FR-012**: The audition chips form the third line
  of the piece card, in this order: enrolled auditions,
  future auditions without enrollment, then one chip
  that counts the past auditions. Past auditions never
  show one by one on a piece card.
- **FR-013**: The piece card identity is three lines:
  title and preparation dot; kind chip, excerpt, note;
  audition chips. The movement is a distinct exposed
  field, so it joins the second line before the
  excerpt: kind chip, movement, excerpt, note, with
  separators only between present parts. The excerpt
  and the note live on the piece-audition link: the
  seed fills the link excerpt on 38 of 100 links and
  the piece excerpt column on none, so the link is
  canonical and the API exposes it on the audition,
  beside the note. Without a caller link, the card
  takes each text from the first enrolled upcoming
  link that carries it, in chip order; a surface with
  its own link passes that link's text.
- **FR-014**: One coloring for every audition chip
  that is not an enrolled upcoming audition: outline
  and muted. The future chip without enrollment, the
  past chip, and the past-count chip share it. The
  enrolled chip keeps the filled primary border.
- **FR-015**: The audition card title is the theater
  and the role: `Teatro (Ruolo)`, composed from the
  exposed `theaterName` and `role` fields, with the
  preparation dot right after it. The priority never
  shows on the card; the weight stays data for
  ordering. The line below the title carries, in
  order: the enrolled or past badge when one applies
  (a future audition without enrollment carries
  neither), the city badge, the instrument badge, and
  the date badge (FR-019). The
  audition chip on a piece card carries the same
  theater and role title. The obligation role, exposed
  as its own field, stays in the title after the role:
  `Teatro (Ruolo, obbligo X)`. No surface loses it.
- **FR-016**: The audition card is two lines: title
  and preparation dot; state, city and instrument
  badges and the date. No days-left beside the date.
  No linked pieces or resources counts line. The
  component takes no days or count props; a surface
  that needs counts renders them outside the card.
- **FR-017**: Each badge on the audition card second
  line carries a Lucide icon before its text, decorative
  (`aria-hidden`): a check on the enrolled badge, a
  history arrow on the past badge, a map pin on the
  city badge, a music note on the instrument badge.
  The piece kind chip stays icon-free.
- **FR-018**: Each audition chip carries a trophy
  icon before the theater and role text, decorative
  (`aria-hidden`), at the badge icon size. The past
  count chip carries the same icon. The diary filter
  chip inherits it from the shared chip component.
- **FR-019**: The date on the audition card is a
  badge in the same family as the city and instrument
  badges, with a calendar icon before the date text,
  decorative (`aria-hidden`), at the badge icon size.
  Icon and date wrap as one unit.
- **FR-020**: No audition chip carries a border, in
  any state. Chips use the filled badge family of the
  kind, city, instrument, and date badges, and state
  reads by fill alone: an enrolled upcoming audition
  carries a primary-tinted fill; a future audition
  without enrollment, a past audition, and the
  past-count chip share one muted fill. The selected
  diary filter state still wins. This supersedes the
  border and outline parts of FR-009 and FR-014.

- **FR-021**: One fixed color per badge type on both
  cards, defined once in the `BADGE_PALETTE` map in
  `cards.tsx`; call sites name the type, never a color.
  Most entries are a muted tinted fill with darker text
  of the same hue, one saturation family on the warm
  theme, with its dark-theme pair; the solid entries are
  named in the table. Text contrast is at least 4.7:1
  in both themes. No badge carries a
  border. The palette, light fill and text, then dark
  fill and text:

  | Type                                | Light                            | Dark                  |
  | ----------------------------------- | -------------------------------- | --------------------- |
  | kind                                | `#f4e5c3` / `#77500f` gold       | `#40331c` / `#ecc987` |
  | audition chip, enrolled             | `#dbead6` / `#245c38` green tint | `#1f3527` / `#93d3a8` |
  | audition chip, other and past count | `#ece5d8` / `#6b5f4c` warm taupe | `#322b21` / `#c4b69c` |
  | audition chip, filter selected      | solid primary                    | solid primary         |
  | state enrolled                      | `#2a7147` / white solid green    | `#1e5636` / white     |
  | state past                          | `#e3e4e0` / `#5d625c` cool grey  | `#2a2d2a` / `#b4b8b1` |
  | city                                | `#e6ead2` / `#55602e` olive      | `#30361f` / `#c2cf92` |
  | instrument                          | solid primary brown              | solid primary brown   |
  | date                                | `#dde6ee` / `#33546e` slate      | `#22303d` / `#a8c6dd` |

  A type never changes color by variant: the kind
  badge is gold for solo and excerpt alike, only the
  label differs. The gold stays over the excerpt clay,
  which sat too close to the primary brown and would
  blur with the instrument badge. State distinctions
  are not variants: the enrolled audition chip against
  the other states, and the enrolled state badge
  against the past one, keep their colors, as the
  owner ordered them.
  Enrollment is the green family on both cards, solid
  on the audition card and tinted on the piece chip. The
  instrument is the atom of the site, so its badge is
  the solid primary brown, the strongest badge on the
  audition card; the selected diary filter chip shares
  that fill on its own surface.
  The diary filter chip inherits the audition chip
  colors; the selected state is the solid primary and
  wins. Slot badges a caller passes keep the caller's
  styling until the rollout maps them to a type. This
  supersedes the fill parts of FR-014 and FR-020.

## Open Questions for the Owner

None. Q-1 is answered by FR-015. Q-2, Q-3, and Q-4
take the sample defaults under the v12 approval
recorded in the status line.
