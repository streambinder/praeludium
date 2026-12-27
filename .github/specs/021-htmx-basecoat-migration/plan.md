# Implementation Plan: htmx 4 and Basecoat Migration

**Branch**: `feat/021-htmx-basecoat-migration`

**Spec**: `.github/specs/021-htmx-basecoat-migration/spec.md`
(Status: Ratified 2026-12-27 with owner amendments)

## Summary

Every form keeps its plain post and gains htmx 4
attributes on the same handler. The server answers an
htmx request with the owning region fragment and a
plain post with the current redirect. Basecoat
components replace the hand-written component CSS.
Authored CSS keeps the warm tokens and the
app-specific visuals. Dark mode follows the system
scheme, toggles from the header, and persists.

Third-party assets load from a content delivery
network wherever possible, in general. jsDelivr
serves htmx 4.0.2 and Basecoat 1.5.2 at pinned
versions with subresource integrity. Google Fonts
serves the fonts. No package manifest, no asset
build step, and no vendored file enters the
repository. The Basecoat bundle is precompiled with
Tailwind CSS v4. It carries only the utilities
Basecoat uses, so authored CSS covers tokens and
app-specific components. No runtime Tailwind
compiler runs in the browser.

## Technical Context

- Rust, axum, MiniJinja templates, SQLite. No schema
  change and no new Rust dependency.
- Page content moves to content templates. The full
  page and the htmx fragment render one template.
- Morph swaps preserve scroll, open details, strip
  position, and timer presentation where the region
  does not own them.
- Bespoke behaviour moves to authored modules in
  `static/`: theme, layout, today, strip, mock, and
  recorder. Each module loads only on pages that run
  it and re-initialises after a swap.
- Only the Basecoat core and range scripts load.
  Native select, details, and radio controls need no
  further Basecoat JavaScript.
- A validation error answers an htmx request with an
  alert fragment retargeted into the form. A plain
  post answers with the same error on an error page.
- The baseline form swaps its own card. The last
  declaration swaps the whole today region, so the
  plan appears with no reload.

## Constitution Check

- One signed commit, branch CI green before the PR,
  rebase merge on the user go-ahead.
- No schema change, so no manual migration on the
  live database.
- Tests beside the code and in the route suite,
  coverage gate at 90%.
- A proposed decision record captures the stack. The
  fleet standard waits for the owner verdict on the
  live report.

## Design

1. The layout loads the pinned network assets, the
   authored style sheet, and the theme script before
   first paint. The header gains a scheme toggle.
2. Buttons, inputs, selects, badges, cards, alerts,
   and panels take Basecoat classes and variants.
   Authored CSS overrides the Basecoat tokens with
   the warm palette in both schemes.
3. Each action handler reads the `HX-Request`
   header. Success returns the region fragment for
   htmx and the redirect for a plain post. A region
   change that owns the address pushes the new
   address.
4. The pieces filter is a GET form. htmx swaps the
   list region and pushes the filter address. A
   plain submit reloads the filtered page.
5. The language change swaps the whole body region,
   so header, navigation, and content change
   together. The cookie rides on both responses.
6. Inline scripts and inline handlers leave the
   templates. Labels and segment data ride in data
   attributes for the authored modules.
7. Route tests cover the fragment, the redirect,
   and the error path of the migrated actions.
