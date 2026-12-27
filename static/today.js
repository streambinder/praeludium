// Today page: plan and manual timers with the bell and
// the screen wake lock, the two-tap skip, the manual
// segment list, availability presets, and baseline
// sliders. Labels and segment data ride in the config
// element the template renders.
(() => {
  function config() {
    return document.getElementById("today-config")?.dataset || {};
  }

  // Availability presets fill the window times.
  document.addEventListener("click", (e) => {
    const preset = e.target.closest(".preset3h, .presetDay");
    if (!preset) return;
    const form = preset.closest("form");
    form.start.value = "09:00";
    form.end.value = preset.classList.contains("preset3h") ? "12:00" : "18:00";
  });

  // The skip button asks for a second tap before it
  // submits: the first tap only arms it for a few
  // seconds. Capture stops htmx and the plain submit.
  document.addEventListener(
    "click",
    (e) => {
      const btn = e.target.closest(".skip-btn");
      if (!btn || btn.dataset.armed) return;
      e.preventDefault();
      e.stopPropagation();
      btn.dataset.armed = "1";
      btn.dataset.label = btn.textContent;
      btn.textContent = config().skipConfirm || btn.textContent;
      btn.removeAttribute("data-variant");
      setTimeout(() => {
        if (!btn.isConnected) return;
        delete btn.dataset.armed;
        btn.textContent = btn.dataset.label;
        btn.dataset.variant = "secondary";
      }, 3000);
    },
    true,
  );

  // Baseline sliders: the save button enables on the
  // first move, and the output names the value. Without
  // JavaScript the button stays enabled and posts.
  document.addEventListener("input", (e) => {
    const slider = e.target.closest(".base-slider");
    if (!slider) return;
    const out = slider.parentElement.querySelector("output");
    out.textContent =
      slider.value === "0" ? config().neverTouched || "0" : `${slider.value}/5`;
    slider.closest("form").querySelector(".base-save").disabled = false;
  });

  function initSegments() {
    const wrap = document.getElementById("segment-wrap");
    const sel = document.getElementById("segment-select");
    const piece = document.querySelector(
      'form.checkin select[name="piece_id"]',
    );
    if (!wrap || !sel || !piece || piece.dataset.segmentInit) return;
    piece.dataset.segmentInit = "1";
    let byPiece = {};
    try {
      byPiece = JSON.parse(config().segments || "{}");
    } catch {
      byPiece = {};
    }
    function sync() {
      const list = byPiece[piece.value] || [];
      sel.innerHTML = "";
      const whole = document.createElement("option");
      whole.value = "";
      whole.textContent = config().segmentWhole || "";
      sel.appendChild(whole);
      for (const s of list) {
        const o = document.createElement("option");
        o.value = s.id;
        o.textContent = s.label;
        sel.appendChild(o);
      }
      wrap.hidden = list.length === 0;
    }
    piece.addEventListener("change", sync);
    sync();
  }

  let bellCtx = null;
  function ensureBell() {
    try {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      if (!bellCtx) bellCtx = new AC();
      if (bellCtx.state === "suspended") bellCtx.resume();
    } catch {
      // No bell on this browser; the timer still runs.
    }
  }
  function strikeBell(delay, vol) {
    const t0 = bellCtx.currentTime + delay;
    const master = bellCtx.createGain();
    master.gain.setValueAtTime(vol, t0);
    master.gain.exponentialRampToValueAtTime(0.0001, t0 + 3);
    master.connect(bellCtx.destination);
    for (const [ratio, gain] of [
      [1, 1],
      [2.02, 0.55],
      [2.74, 0.35],
      [3.76, 0.22],
      [5.4, 0.1],
    ]) {
      const osc = bellCtx.createOscillator();
      const g = bellCtx.createGain();
      osc.type = "sine";
      osc.frequency.value = 659.25 * ratio;
      g.gain.value = gain;
      osc.connect(g);
      g.connect(master);
      osc.start(t0);
      osc.stop(t0 + 3);
    }
  }
  // The bell rings twice when a running plan timer
  // reaches the suggested minutes of the piece.
  function bell() {
    if (!bellCtx) return;
    try {
      if (bellCtx.state === "suspended") bellCtx.resume();
      strikeBell(0, 0.22);
      strikeBell(1.5, 0.14);
    } catch {
      // A silent bell never breaks the timer.
    }
  }

  // Screen wake lock, held only while a plan timer with
  // a preset target runs: a locked phone suspends the
  // page, so the bell would only ring on unlock, late.
  // The manual timer has no target and never rings, so
  // it never holds the lock. The browser releases the
  // lock itself when the tab hides; it is re-requested
  // when the tab is visible again.
  let wakeTimers = [];
  let wakeSentinel = null;
  function requestWakeLock() {
    if (!("wakeLock" in navigator) || wakeSentinel) return;
    try {
      navigator.wakeLock.request("screen").then(
        (s) => {
          wakeSentinel = s;
          wakeSentinel.addEventListener("release", () => {
            wakeSentinel = null;
            if (document.visibilityState === "visible") updateWakeLock();
          });
        },
        () => {
          wakeSentinel = null;
        },
      );
    } catch {
      wakeSentinel = null;
    }
  }
  function releaseWakeLock() {
    if (!wakeSentinel) return;
    try {
      wakeSentinel.release();
    } catch {
      // Already released by the browser.
    }
    wakeSentinel = null;
  }
  function updateWakeLock() {
    const need = wakeTimers.some((t) => t.targetMs > 0 && t.isRunning());
    if (need) requestWakeLock();
    else releaseWakeLock();
  }

  function fmt(ms) {
    const s = Math.floor(ms / 1000);
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${m}:${r < 10 ? "0" : ""}${r}`;
  }

  let paints = [];
  let interval = null;
  function initTimers() {
    paints = [];
    wakeTimers = [];
    document.querySelectorAll(".timer").forEach((el) => {
      const display = el.querySelector(".timer-display");
      const toggle = el.querySelector(".timer-toggle");
      const done = el.querySelector(".timer-done");
      const form = el.closest("form");
      const select = el.dataset.manual
        ? form.querySelector('select[name="piece_id"]')
        : null;
      const pieceId = () => (select ? select.value : el.dataset.piece);
      let key = null;
      let state = { acc: 0, since: 0 };
      const targetMs = (parseInt(el.dataset.suggested, 10) || 0) * 60000;
      let seenBelow = false;
      function load() {
        const p = pieceId();
        key = p ? `praeludium-timer-${el.dataset.day}-${p}` : null;
        state = { acc: 0, since: 0 };
        if (!key) return;
        try {
          const saved = JSON.parse(localStorage.getItem(key) || "null");
          if (saved && typeof saved.acc === "number") state = saved;
        } catch {
          // A corrupt entry starts the timer fresh.
        }
      }
      function save() {
        if (!key) return;
        try {
          localStorage.setItem(key, JSON.stringify(state));
        } catch {
          // Storage full or blocked; the timer still runs.
        }
      }
      const elapsed = () =>
        state.acc + (state.since ? Date.now() - state.since : 0);
      function paint() {
        if (!el.isConnected) return;
        const ms = elapsed();
        if (targetMs > 0) {
          if (ms < targetMs) seenBelow = true;
          if (state.since && seenBelow && !state.rung && ms >= targetMs) {
            state.rung = true;
            save();
            bell();
          }
        }
        display.textContent = fmt(ms);
        const L = config();
        toggle.textContent = state.since
          ? L.pause
          : state.acc > 0
            ? L.resume
            : L.start;
        toggle.disabled = !pieceId();
        done.hidden = ms < 1000;
        display.classList.toggle("running", !!state.since);
      }
      el._timer = {
        toggle() {
          if (!pieceId()) return;
          ensureBell();
          if (state.since) {
            state.acc = elapsed();
            state.since = 0;
          } else {
            state.since = Date.now();
          }
          save();
          paint();
          updateWakeLock();
        },
        done() {
          let mins = Math.round(elapsed() / 60000);
          if (mins < 1) mins = 1;
          const input = form.querySelector('input[name="minutes"]');
          if (input) input.value = mins;
          state = { acc: 0, since: 0 };
          if (key) {
            try {
              localStorage.removeItem(key);
            } catch {
              // Nothing to clear.
            }
          }
          paint();
          updateWakeLock();
        },
        reload() {
          load();
          paint();
        },
      };
      load();
      paint();
      paints.push(paint);
      wakeTimers.push({
        targetMs,
        isRunning: () => !!state.since,
      });
    });
    if (paints.length && !interval) {
      interval = setInterval(
        () =>
          paints.forEach((p) => {
            p();
          }),
        500,
      );
    }
    updateWakeLock();
  }

  function initBaseline() {
    document.querySelectorAll(".base-save").forEach((btn) => {
      btn.disabled = true;
    });
  }

  function init() {
    initSegments();
    initTimers();
    initBaseline();
  }
  document.addEventListener("click", (e) => {
    const toggle = e.target.closest(".timer-toggle");
    if (toggle) toggle.closest(".timer")?._timer?.toggle();
    const done = e.target.closest(".timer-done");
    if (done) done.closest(".timer")?._timer?.done();
  });
  document.addEventListener("change", (e) => {
    const select = e.target.closest('select[name="piece_id"]');
    const timer = select?.closest("form")?.querySelector(".timer");
    if (timer?._timer) timer._timer.reload();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") updateWakeLock();
  });
  document.addEventListener("htmx:after:swap", init);
  init();
})();
