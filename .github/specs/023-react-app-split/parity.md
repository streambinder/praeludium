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
