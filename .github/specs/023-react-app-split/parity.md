# Parity checklist: phase 3

Verified 2026-12-28 on seeded local data through the
parallel `/app/` surface, headless Chromium at 360, 390
and 1280 pixels in light and dark schemes, plus one
end-to-end smoke: start timer, navigate, log session,
diary, settings. No horizontal overflow, no page errors.

- [x] Today: availability presets, add and delete;
      strip with cluster leader and hidden chip; plan
      cards; timers with bell, wake lock and the current
      `localStorage` key; log with confidence and note;
      two-tap skip; manual log with segment selection;
      done and skipped cards; readiness summary;
      baseline sliders with progress.
- [x] Pieces: search, audition and kind filters,
      pagination in the address, preparation pins.
- [x] Auditions: priority order, drag reorder by
      mouse, touch and keyboard, past section,
      enrollment badges; detail rounds, links, cluster
      subcards, enrollment, mock and readiness entries.
- [x] Mock: setup, create, run one piece at a time,
      rating slider reset per piece, note, skip, delete,
      recording upload during the run.
- [x] Diary: preparation map filter chips with past
      pieces only when selected, statistics charts with
      immediate values, day list and day detail, piece
      detail with sparkline, history, recordings,
      share create, copy and revoke, delete.
- [x] Settings: formula coefficients, priorities for
      enrolled upcoming auditions, six languages.
- [x] Recorder: capture, level meter, playback,
      multipart upload, permission and device errors.
- [x] Shell: five-section navigation, brand mark,
      three-state theme with live system following,
      manifest and themed icons, six catalogs with
      plurals and locale numbers.

Accepted differences, named:

- The parallel app lives under `/app/` until cutover;
  page paths inside it match the current paths.
- The mock setup pool is expressed by mode, round and
  best-only, as today; the API exposes no piece pool.
- A preparation tile tap on touch navigates to the
  piece, as today; the tooltip shows on hover and focus.

## Phase 4 cutover

Verified 2026-12-28 on seeded local data through the
root surface, headless Chromium, before the pull
request. The daily-user trial was skipped by owner
decision after the parallel walk; the cutover goes
direct. Live verification (T020) runs after the merge
and deploy.

- [x] App routes on the root paths: `/`, `/pieces`,
      `/auditions`, audition detail, readiness, mock
      setup and run, `/diary`, diary day and piece,
      `/settings` serve the entry document with no
      cache. Ten routes at 360, 390, and 1280 pixels
      in light and dark schemes: no horizontal
      overflow, no page or console errors.
- [x] `/app`, `/app/`, and `/app/*` answer permanent
      redirects to the root equivalents, query kept.
      Legacy Italian GET paths keep their permanent
      redirects. Legacy POST forwards and the HTML
      form posts answer 404, or 405 where the app
      owns the path.
- [x] No fallback outside the app routes: `/api/`
      misses stay JSON 404, share misses, `/healthz`,
      unknown paths, and missing assets answer 404,
      never the entry document. Hashed assets carry
      immutable cache headers.
- [x] Manifest at the root with `start_url` and
      `scope` on `/`, root icons, three-state theme
      cycling system, light, dark in the browser.
- [x] Timer continuity: a running state written
      under the current key
      `praeludium-timer-{day}-{piece}` before the
      flip shows its true elapsed time on the root
      surface and survives navigation. Smoke: start
      timer, log a 25-minute session, read it in the
      diary day, settings theme cycle.
- [x] Share on seeded data: upload, share page and
      audio answer 200, the token is unchanged after
      a restart on the same data directory. No schema
      change rides the cutover; rollback is the
      previous image on the same data.
- [x] Gates: backend 223 tests, line coverage
      93.38%, clippy and format clean; app typecheck,
      lint, 19 tests, build; initial load 146,639
      bytes gzip against the unchanged 204,800
      budget; OpenAPI and client regeneration show
      no drift. Deploy answer check reads `/` and
      `/api/today`.
- [x] Generated files under FR-016: the OpenAPI
      document, removed from the repository by an
      intermediate change, is restored committed and
      byte-identical to its pre-removal content; it
      and the generated client carry
      `linguist-generated` in `.gitattributes`, and
      every client file carries the generator
      do-not-edit header.
- [x] Component audit under FR-015: no low-risk
      substitution inside the cutover. Declared
      follow-up candidates: maintained chart library
      (Q-6), maintained drag library, Radix tooltip,
      string helper against a maintained i18n library
      (Q-3). Custom by domain: timer store, recorder,
      preparation map, sparkline. Native range,
      checkbox, and details elements stay built-in.

Accepted differences, named:

- The HTML handlers and templates stay in the tree,
  unmounted, until the retire phase deletes them
  with their route tests. The embedded `/static/`
  files stay served until then, so an installed
  manifest instance keeps its icons while it updates
  to the root manifest.
- Legacy GET redirects to edit paths keep their
  targets; those paths answer 404, as before.
