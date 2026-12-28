/**
 * Pure reorder logic shared by the auditions priority list.
 * The DOM drag (mouse HTML5, touch pointer, keyboard) lives
 * in the route; everything decidable without the DOM is here.
 */

/**
 * Move the item at `from` to index `to`, returning a new
 * list. Out-of-range indexes clamp to the ends; a move that
 * lands where it started returns an equal copy.
 */
export function reorder<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  if (next.length === 0) return next;
  const start = clamp(from, 0, next.length - 1);
  const target = clamp(to, 0, next.length - 1);
  if (start === target) return next;
  const [moved] = next.splice(start, 1);
  next.splice(target, 0, moved as T);
  return next;
}

/**
 * Priority weight for one position in the ordered enrolled
 * list, mirroring the backend rule: first place is 5, each
 * next place steps down by one, floored at 1.
 */
export function priorityWeight(position: number): number {
  return clamp(5 - position, 1, 5);
}

/** Weights for a whole ordered list, by position. */
export function priorityWeights(count: number): number[] {
  return Array.from({ length: Math.max(0, count) }, (_, i) =>
    priorityWeight(i),
  );
}

export interface RowRect {
  top: number;
  height: number;
}

/**
 * Drop index for a pointer at `y` over rows laid out at
 * `rects` (recorded at drag start, so sibling shifts never
 * feed back into the measurement): the count of other rows
 * whose midpoint the pointer has passed.
 */
export function dropIndex(
  rects: readonly RowRect[],
  y: number,
  from: number,
): number {
  let target = 0;
  rects.forEach((rect, index) => {
    if (index === from) return;
    if (y > rect.top + rect.height / 2) target += 1;
  });
  return target;
}

/**
 * Vertical shift for the sibling at `index` while the row
 * from `start` hovers over `target`: rows between the two
 * slots move by one slot (`slot` px) to open the drop space.
 */
export function shiftOffset(
  index: number,
  start: number,
  target: number,
  slot: number,
): number {
  if (start < target && index > start && index <= target) return -slot;
  if (target < start && index >= target && index < start) return slot;
  return 0;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}
