import type { CSSProperties } from "react";

/**
 * Preparation map geometry. One gap token drives both the
 * space between tiles and the space between the outer tiles
 * and the map container, so the two cannot drift apart: a
 * tile edge shared with a neighbour insets by half the gap
 * on each side, a tile edge on the container insets by the
 * full gap.
 *
 * The container is `rounded-lg` with a 1px border, so its
 * inner corner radius is `var(--radius) - 1px`. A corner
 * tile sits one gap inside that edge; giving its outer
 * corner `var(--radius) - 1px - gap` keeps the two arcs
 * concentric instead of overlapping. Every other tile
 * corner keeps the plain tile radius.
 */
export const PREPMAP_GAP_PX = 6;

const TILE_RADIUS_PX = 6;
const CONTAINER_BORDER_PX = 1;
const EPS = 0.01;

export type PrepTileRect = {
  x: number;
  y: number;
  w: number;
  h: number;
};

export function prepTileStyle(tile: PrepTileRect): CSSProperties {
  const half = PREPMAP_GAP_PX / 2;
  const atLeft = tile.x < EPS;
  const atRight = tile.x + tile.w > 100 - EPS;
  const atTop = tile.y < EPS;
  const atBottom = tile.y + tile.h > 100 - EPS;
  const insetLeft = atLeft ? PREPMAP_GAP_PX : half;
  const insetRight = atRight ? PREPMAP_GAP_PX : half;
  const insetTop = atTop ? PREPMAP_GAP_PX : half;
  const insetBottom = atBottom ? PREPMAP_GAP_PX : half;
  const corner = `calc(var(--radius) - ${
    CONTAINER_BORDER_PX + PREPMAP_GAP_PX
  }px)`;
  return {
    left: `calc(${tile.x}% + ${insetLeft}px)`,
    top: `calc(${tile.y}% + ${insetTop}px)`,
    width: `calc(${tile.w}% - ${insetLeft + insetRight}px)`,
    height: `calc(${tile.h}% - ${insetTop + insetBottom}px)`,
    borderTopLeftRadius: atLeft && atTop ? corner : TILE_RADIUS_PX,
    borderTopRightRadius: atRight && atTop ? corner : TILE_RADIUS_PX,
    borderBottomRightRadius: atRight && atBottom ? corner : TILE_RADIUS_PX,
    borderBottomLeftRadius: atLeft && atBottom ? corner : TILE_RADIUS_PX,
  };
}
