import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";

import {
  axisTickLabels,
  BarChart,
  chartAxis,
  formatAxisValue,
  LineChart,
  xLabelLayout,
} from "./charts";

describe("chartAxis", () => {
  it("rounds the weekly-days axis to whole steps above the max", () => {
    const axis = chartAxis(0, 7, true);
    expect(axis.ticks).toEqual([0, 2, 4, 6, 8]);
    expect(axis.max).toBe(8);
  });

  it("rounds a count axis to multiples of five", () => {
    expect(chartAxis(0, 16, true).ticks).toEqual([0, 5, 10, 15, 20]);
  });

  it("keeps a fixed 0-5 domain and ticks every unit", () => {
    const axis = chartAxis(0, 5, true, true);
    expect(axis.min).toBe(0);
    expect(axis.max).toBe(5);
    expect(axis.ticks).toEqual([0, 1, 2, 3, 4, 5]);
  });

  it("extends an unfixed top to the next tick", () => {
    const axis = chartAxis(0, 9.8);
    expect(axis.ticks).toEqual([0, 2, 4, 6, 8, 10]);
    expect(axis.max).toBe(10);
  });

  it("uses coarse steps for large ranges", () => {
    expect(chartAxis(0, 132).ticks).toEqual([0, 50, 100, 150]);
  });

  it("uses fractional steps for small ranges without float noise", () => {
    expect(chartAxis(0, 0.8).ticks).toEqual([0, 0.2, 0.4, 0.6, 0.8]);
    expect(chartAxis(0, 1).ticks).toEqual([0, 0.2, 0.4, 0.6, 0.8, 1]);
  });

  it("handles a degenerate range", () => {
    const axis = chartAxis(3, 3);
    expect(axis.max).toBeGreaterThan(axis.min);
    expect(axis.ticks.length).toBeGreaterThan(1);
  });
});

describe("axis labels", () => {
  it("formats values rounded instead of raw floats", () => {
    expect(formatAxisValue(7)).toBe("7");
    expect(formatAxisValue(2.333333)).toBe("2.33");
    expect(formatAxisValue(4.666667)).toBe("4.67");
    expect(formatAxisValue(0.30000004)).toBe("0.3");
  });

  it("drops labels that duplicate after formatting", () => {
    const labels = axisTickLabels([0, 0.2, 0.4, 0.6, 0.8, 1], (v) =>
      String(Math.round(v)),
    );
    expect(labels).toEqual(["0", null, null, "1", null, null]);
  });
});

describe("xLabelLayout", () => {
  const dates = [
    "28 set 2026",
    "5 ott 2026",
    "12 ott 2026",
    "19 ott 2026",
    "26 ott 2026",
    "2 nov 2026",
    "9 nov 2026",
    "16 nov 2026",
    "23 nov 2026",
    "30 nov 2026",
    "7 dic 2026",
    "14 dic 2026",
    "21 dic 2026",
    "28 dic 2026",
  ];

  it("shows the last date without overlapping its neighbour", () => {
    const slot = (720 - 44 - 16) / dates.length;
    const positions = dates.map((_, i) => 44 + slot * i + slot / 2);
    const shown = xLabelLayout(dates, positions);
    const indexes = shown.map((label) => label.index);
    expect(indexes).toContain(dates.length - 1);
    expect(indexes).not.toContain(dates.length - 2);
    for (let i = 1; i < shown.length; i++) {
      const gap =
        shown[i].x -
        dates[shown[i].index].length * 3.5 -
        (shown[i - 1].x + dates[shown[i - 1].index].length * 3.5);
      expect(gap).toBeGreaterThanOrEqual(10);
    }
  });

  it("clamps edge labels inside the viewBox", () => {
    const positions = dates.map((_, i) => 44 + (i * (720 - 44 - 16)) / 13);
    const shown = xLabelLayout(dates, positions);
    for (const label of shown) {
      const half = dates[label.index].length * 3.5;
      expect(label.x - half).toBeGreaterThanOrEqual(0);
      expect(label.x + half).toBeLessThanOrEqual(720);
    }
    expect(shown[shown.length - 1].index).toBe(dates.length - 1);
  });

  it("shows every short label when they fit", () => {
    const labels = ["< 15m", "15-30m", "30-60m", "1-2h", "> 2h"];
    const slot = (720 - 44 - 16) / labels.length;
    const shown = xLabelLayout(
      labels,
      labels.map((_, i) => 44 + slot * i + slot / 2),
    );
    expect(shown.map((label) => label.index)).toEqual([0, 1, 2, 3, 4]);
  });

  it("handles a single label", () => {
    expect(xLabelLayout(["28 dic 2026"], [374])).toEqual([
      { index: 0, x: 374 },
    ]);
    expect(xLabelLayout([], [])).toEqual([]);
  });
});

describe("chart rendering", () => {
  it("renders round y labels and a non-overlapping last x label", () => {
    const html = renderToString(
      <BarChart
        ariaLabel="constancy"
        maxValue={7}
        data={Array.from({ length: 14 }, (_, i) => ({
          label: i === 13 ? "28 dic 2026" : i === 12 ? "21 dic 2026" : `w${i}`,
          value: (i % 7) + 1,
        }))}
      />,
    );
    for (const tick of [">0<", ">2<", ">4<", ">6<", ">8<"]) {
      expect(html).toContain(tick);
    }
    expect(html).not.toContain("66667");
    expect(html).toContain(">28 dic 2026<");
    expect(html).not.toContain(">21 dic 2026<");
  });

  it("renders integer ticks on a fixed 0-5 line chart", () => {
    const html = renderToString(
      <LineChart
        ariaLabel="confidence"
        minValue={0}
        maxValue={5}
        formatValue={(v) => v.toFixed(1)}
        series={[
          {
            points: [
              { label: "a", value: 3 },
              { label: "b", value: 4 },
            ],
          },
        ]}
      />,
    );
    for (const tick of ["0.0", "1.0", "2.0", "3.0", "4.0", "5.0"]) {
      expect(html).toContain(`>${tick}<`);
    }
  });
});
