export interface TimerState {
  acc: number;
  since: number;
  rung?: boolean;
}

export interface ActiveTimer {
  day: string;
  pieceId: number;
  title: string;
  targetMin: number;
}

const listeners = new Set<() => void>();
let active: ActiveTimer | null = null;
let bellCtx: AudioContext | null = null;
let wakeSentinel: WakeLockSentinel | null = null;
let timerUser: string | null = null;

/** Scope timer storage to the signed-in user (FR-044). */
export function setTimerUser(email: string | null): void {
  if (timerUser === email) return;
  timerUser = email;
  active = null;
  notify();
}

export function timerKey(day: string, pieceId: number): string {
  return `praeludium-timer-${timerUser ?? "anonymous"}-${day}-${pieceId}`;
}

/** Remove every timer entry of one user; logout calls this. */
export function clearUserTimers(email: string): void {
  const prefix = `praeludium-timer-${email}-`;
  try {
    const keys: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (key?.startsWith(prefix)) keys.push(key);
    }
    for (const key of keys) localStorage.removeItem(key);
  } catch {
    // Nothing to clear.
  }
  if (timerUser === email) active = null;
  notify();
}

export function loadTimer(day: string, pieceId: number): TimerState {
  try {
    const saved = JSON.parse(
      localStorage.getItem(timerKey(day, pieceId)) || "null",
    ) as TimerState | null;
    if (saved && typeof saved.acc === "number") return saved;
  } catch {
    // A corrupt entry starts the timer fresh.
  }
  return { acc: 0, since: 0 };
}

export function saveTimer(
  day: string,
  pieceId: number,
  state: TimerState,
): void {
  try {
    localStorage.setItem(timerKey(day, pieceId), JSON.stringify(state));
  } catch {
    // Storage full or blocked; the timer still runs.
  }
  notify();
}

export function clearTimer(day: string, pieceId: number): void {
  try {
    localStorage.removeItem(timerKey(day, pieceId));
  } catch {
    // Nothing to clear.
  }
  if (active?.day === day && active.pieceId === pieceId) active = null;
  notify();
}

export function elapsedMs(state: TimerState, now = Date.now()): number {
  return state.acc + (state.since ? now - state.since : 0);
}

export function fmtClock(ms: number): string {
  const s = Math.floor(ms / 1000);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r < 10 ? "0" : ""}${r}`;
}

function notify(): void {
  for (const fn of listeners) fn();
}

export function subscribeTimer(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export function getActiveTimer(): ActiveTimer | null {
  return active;
}

function ensureBell(): void {
  try {
    const AC =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext })
        .webkitAudioContext;
    if (!AC) return;
    if (!bellCtx) bellCtx = new AC();
    if (bellCtx.state === "suspended") void bellCtx.resume();
  } catch {
    // No bell on this browser; the timer still runs.
  }
}

function strike(at: number): void {
  if (!bellCtx) return;
  const master = bellCtx.createGain();
  master.gain.value = 0.25;
  master.connect(bellCtx.destination);
  for (const [freq, gain] of [
    [880, 1],
    [1318.5, 0.5],
    [1760, 0.25],
  ] as const) {
    const osc = bellCtx.createOscillator();
    const g = bellCtx.createGain();
    osc.frequency.value = freq;
    g.gain.setValueAtTime(gain, at);
    g.gain.exponentialRampToValueAtTime(0.0001, at + 1.6);
    osc.connect(g).connect(master);
    osc.start(at);
    osc.stop(at + 1.7);
  }
}

export function ringBell(): void {
  if (!bellCtx) return;
  try {
    if (bellCtx.state === "suspended") void bellCtx.resume();
    strike(bellCtx.currentTime);
    strike(bellCtx.currentTime + 0.9);
  } catch {
    // A silent bell never breaks the timer.
  }
}

async function syncWakeLock(running: boolean): Promise<void> {
  try {
    if (running && "wakeLock" in navigator && !wakeSentinel) {
      wakeSentinel = await navigator.wakeLock.request("screen");
      wakeSentinel.addEventListener("release", () => {
        wakeSentinel = null;
      });
    } else if (!running && wakeSentinel) {
      await wakeSentinel.release();
      wakeSentinel = null;
    }
  } catch {
    // Wake lock is best effort.
  }
}

export function toggleTimer(timer: ActiveTimer): TimerState {
  ensureBell();
  const state = loadTimer(timer.day, timer.pieceId);
  if (state.since) {
    state.acc = elapsedMs(state);
    state.since = 0;
    void syncWakeLock(false);
  } else {
    state.since = Date.now();
    active = timer;
    void syncWakeLock(true);
  }
  saveTimer(timer.day, timer.pieceId, state);
  return state;
}

/** Check the bell for the active timer; call on each tick. */
export function tickTimer(): void {
  if (!active || active.targetMin <= 0) return;
  const state = loadTimer(active.day, active.pieceId);
  if (!state.since || state.rung) return;
  if (elapsedMs(state) >= active.targetMin * 60000) {
    state.rung = true;
    saveTimer(active.day, active.pieceId, state);
    ringBell();
  }
}
