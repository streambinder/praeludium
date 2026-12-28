import { describe, expect, it } from "vitest";

import {
  dropIndex,
  priorityWeight,
  priorityWeights,
  reorder,
  shiftOffset,
} from "./drag";

describe("reorder", () => {
  it("moves an item down", () => {
    expect(reorder(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
  });

  it("moves an item up", () => {
    expect(reorder(["a", "b", "c", "d"], 3, 1)).toEqual(["a", "d", "b", "c"]);
  });

  it("swaps neighbours for one-step keyboard moves", () => {
    expect(reorder([1, 2, 3], 1, 2)).toEqual([1, 3, 2]);
    expect(reorder([1, 2, 3], 1, 0)).toEqual([2, 1, 3]);
  });

  it("returns an equal copy when from equals to", () => {
    const list = ["a", "b"];
    const next = reorder(list, 1, 1);
    expect(next).toEqual(list);
    expect(next).not.toBe(list);
  });

  it("clamps out-of-range indexes to the ends", () => {
    expect(reorder(["a", "b", "c"], 0, 99)).toEqual(["b", "c", "a"]);
    expect(reorder(["a", "b", "c"], 2, -5)).toEqual(["c", "a", "b"]);
    expect(reorder(["a", "b", "c"], -5, 99)).toEqual(["b", "c", "a"]);
  });

  it("handles empty and single-item lists", () => {
    expect(reorder([], 0, 0)).toEqual([]);
    expect(reorder(["a"], 0, 3)).toEqual(["a"]);
  });

  it("does not mutate the input", () => {
    const list = ["a", "b", "c"];
    reorder(list, 0, 2);
    expect(list).toEqual(["a", "b", "c"]);
  });
});

describe("priorityWeight", () => {
  it("steps down from 5 and floors at 1", () => {
    expect(priorityWeights(8)).toEqual([5, 4, 3, 2, 1, 1, 1, 1]);
    expect(priorityWeight(0)).toBe(5);
    expect(priorityWeight(4)).toBe(1);
    expect(priorityWeights(0)).toEqual([]);
  });
});

describe("dropIndex", () => {
  const rects = [
    { top: 0, height: 50 },
    { top: 58, height: 50 },
    { top: 116, height: 50 },
  ];

  it("counts other rows whose midpoint is passed", () => {
    expect(dropIndex(rects, 10, 0)).toBe(0);
    expect(dropIndex(rects, 90, 0)).toBe(1);
    expect(dropIndex(rects, 200, 0)).toBe(2);
    expect(dropIndex(rects, 10, 2)).toBe(0);
    expect(dropIndex(rects, 60, 2)).toBe(1);
    expect(dropIndex(rects, 90, 2)).toBe(2);
  });

  it("keeps the start slot while over its own row", () => {
    expect(dropIndex(rects, 80, 1)).toBe(1);
  });
});

describe("shiftOffset", () => {
  it("shifts rows between start and target up when dragging down", () => {
    expect(shiftOffset(1, 0, 2, 58)).toBe(-58);
    expect(shiftOffset(2, 0, 2, 58)).toBe(-58);
    expect(shiftOffset(3, 0, 2, 58)).toBe(0);
    expect(shiftOffset(0, 0, 2, 58)).toBe(0);
  });

  it("shifts rows between target and start down when dragging up", () => {
    expect(shiftOffset(1, 3, 1, 58)).toBe(58);
    expect(shiftOffset(2, 3, 1, 58)).toBe(58);
    expect(shiftOffset(0, 3, 1, 58)).toBe(0);
  });

  it("shifts nothing when target equals start", () => {
    expect(shiftOffset(1, 1, 1, 58)).toBe(0);
    expect(shiftOffset(2, 1, 1, 58)).toBe(0);
  });
});
