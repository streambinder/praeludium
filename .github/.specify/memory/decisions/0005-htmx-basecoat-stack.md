# Server-Rendered Hypermedia with htmx and Basecoat

## Status

Proposed on 2026-12-27. Superseded by decision
0007 on 2026-12-28: first for Praeludium, then as
the fleet standard with the owner verdict of the
same day, after live use of the cycle 023 pilot.

## Context and Problem Statement

The web surfaces render HTML on the server and carry
hand-written CSS and JavaScript. Forms post and
reload the whole page. Each surface owns its
component rules, so the same button, card, and input
exist in several hand-written copies. The owner
wants a modern, fast, attractive interface direction
that the Go and Rust surfaces can share without a
client framework.

## Considered Options

1. Keep the hand-written CSS and JavaScript. The
   cost is zero migration and full ownership of
   every component rule and interaction.
2. Server-rendered hypermedia: htmx 4 for
   interaction, Basecoat for the design system,
   authored CSS for tokens and app-specific
   visuals, and bespoke JavaScript islands only
   where the platform needs them. Third-party
   assets load from a content delivery network
   wherever possible, in general, at pinned
   versions. Sharing across Go and Rust happens at
   the HTML and CSS contract level.
3. Datastar. It unifies signals and server-sent
   events, but its Go SDK targets `net/http` while
   the Go surfaces run Fiber, and several
   conveniences sit in a paid tier that cannot ship
   in a public repository.
4. A client framework such as Svelte or React. It
   duplicates routing, state, and types on the
   client for surfaces that are forms and lists.

## Decision Outcome

Proposed option: option 2, proven first on the
whole Praeludium interface in cycle 021. Navigation
stays plain links. Every form works through htmx
and through a plain post on one handler and one
validation, so an unreachable asset network or
disabled JavaScript degrades to the classic flow.

Owner directive, 2026-12-27: reuse the htmx 4 and
Basecoat built-ins as much as possible. Customize
only the palette and the font. Defaults carry every
component the library covers, for consistency and
for fewer untested customization error surfaces.
Authored CSS and JavaScript remain only where no
built-in covers the behaviour or the visual.

## Consequences

- Positive: no JSON API, no client router, and no
  duplicated types. The server keeps rendering
  HTML.
- Positive: no asset pipeline and no vendored or
  generated third-party file in any repository.
- Positive: one component vocabulary across the Go
  and Rust surfaces, with per-surface tokens.
- Negative: the precompiled Basecoat bundle carries
  every component, so the style sheet grows against
  a hand-written one. The report names the bytes.
- Negative: pinned network versions have no
  Dependabot update. A bump is a manual change with
  a new integrity hash.
- Negative: a page depends on the asset network for
  its design system and interaction layer. The
  plain post fallback bounds the failure.
- Neutral: the mobile application stays outside
  this web-surface standard.
