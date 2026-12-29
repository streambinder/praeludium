import { describe, expect, it } from "vitest";

import { PREPMAP_GAP_PX, prepTileStyle } from "./prepmap";

const CORNER = `calc(var(--radius) - ${1 + PREPMAP_GAP_PX}px)`;

describe("prepTileStyle", () => {
  it("insets a corner tile by the full gap on the container edges", () => {
    const style = prepTileStyle({ x: 0, y: 0, w: 40, h: 50 });
    expect(style.left).toBe(`calc(0% + ${PREPMAP_GAP_PX}px)`);
    expect(style.top).toBe(`calc(0% + ${PREPMAP_GAP_PX}px)`);
    // Shared edges inset by half the gap, so two neighbours
    // leave exactly one gap between them: the same space the
    // outer tile leaves against the container.
    expect(style.width).toBe(
      `calc(40% - ${PREPMAP_GAP_PX + PREPMAP_GAP_PX / 2}px)`,
    );
    expect(style.height).toBe(
      `calc(50% - ${PREPMAP_GAP_PX + PREPMAP_GAP_PX / 2}px)`,
    );
  });

  it("rounds only the outer corner concentrically with the container", () => {
    const style = prepTileStyle({ x: 0, y: 0, w: 40, h: 50 });
    expect(style.borderTopLeftRadius).toBe(CORNER);
    expect(style.borderTopRightRadius).toBe(6);
    expect(style.borderBottomRightRadius).toBe(6);
    expect(style.borderBottomLeftRadius).toBe(6);
  });

  it("keeps interior and edge tiles on the plain tile radius", () => {
    const style = prepTileStyle({ x: 40, y: 0, w: 30, h: 50 });
    expect(style.left).toBe(`calc(40% + ${PREPMAP_GAP_PX / 2}px)`);
    expect(style.width).toBe(`calc(30% - ${PREPMAP_GAP_PX}px)`);
    expect(style.top).toBe(`calc(0% + ${PREPMAP_GAP_PX}px)`);
    expect(style.borderTopLeftRadius).toBe(6);
    expect(style.borderTopRightRadius).toBe(6);
  });

  it("rounds the bottom-right corner of the last tile", () => {
    const style = prepTileStyle({ x: 70, y: 50, w: 30, h: 50 });
    expect(style.left).toBe(`calc(70% + ${PREPMAP_GAP_PX / 2}px)`);
    expect(style.width).toBe(
      `calc(30% - ${PREPMAP_GAP_PX / 2 + PREPMAP_GAP_PX}px)`,
    );
    expect(style.borderBottomRightRadius).toBe(CORNER);
    expect(style.borderBottomLeftRadius).toBe(6);
  });

  it("rounds all four corners of a single full-map tile", () => {
    const style = prepTileStyle({ x: 0, y: 0, w: 100, h: 100 });
    expect(style.width).toBe(`calc(100% - ${2 * PREPMAP_GAP_PX}px)`);
    expect(style.height).toBe(`calc(100% - ${2 * PREPMAP_GAP_PX}px)`);
    expect(style.borderTopLeftRadius).toBe(CORNER);
    expect(style.borderTopRightRadius).toBe(CORNER);
    expect(style.borderBottomRightRadius).toBe(CORNER);
    expect(style.borderBottomLeftRadius).toBe(CORNER);
  });
});
