import { useState } from "react";

export type ChartPoint = {
  id?: string;
  label: string;
  value: number;
  tooltip?: string;
};

export type ChartSeries = {
  name?: string;
  points: ChartPoint[];
  dashed?: boolean;
};

type Active = { x: number; y: number; text: string } | null;

const W = 720;
const PAD_L = 44;
const PAD_R = 16;
const PAD_T = 18;
const PAD_B = 30;
const SERIES_COLORS = [
  "var(--primary)",
  "var(--gold)",
  "var(--done)",
  "var(--pin)",
];

function Tooltip({ active, height }: { active: Active; height: number }) {
  if (!active) return null;
  const left = Math.min(92, Math.max(8, (active.x / W) * 100));
  const top = Math.max(0, (active.y / height) * 100);
  return (
    <div
      role="status"
      className="pointer-events-none absolute z-10 max-w-[calc(100%-1rem)] -translate-x-1/2 -translate-y-[calc(100%+8px)] rounded-full bg-foreground px-3 py-1 text-center text-xs font-semibold whitespace-nowrap text-background shadow-lg"
      style={{ left: `${left}%`, top: `${top}%` }}
    >
      {active.text}
    </div>
  );
}

/** Default value formatter: rounded, never a raw float. */
export function formatAxisValue(value: number): string {
  return String(Math.round(value * 100) / 100);
}

function roundTick(value: number): number {
  return Number(value.toFixed(10));
}

/** Nice 1/2/5 × 10^n step for about four intervals across the span. */
function niceStep(span: number): number {
  const raw = span / 4;
  const base = 10 ** Math.floor(Math.log10(raw));
  const norm = raw / base;
  const factor =
    norm >= Math.sqrt(50)
      ? 10
      : norm >= Math.sqrt(10)
        ? 5
        : norm >= Math.sqrt(2)
          ? 2
          : 1;
  return factor * base;
}

export type ChartAxis = { min: number; max: number; ticks: number[] };

/**
 * Axis domain and grid ticks on round numbers. A bound the caller did
 * not fix extends outward to the nearest tick, so the top gridline is
 * at or above the data and bars never overflow the plot.
 */
export function chartAxis(
  min: number,
  max: number,
  fixMin = false,
  fixMax = false,
): ChartAxis {
  const top = max > min ? max : min + 1;
  const step = niceStep(top - min);
  const lo = fixMin ? min : Math.floor(min / step) * step;
  let hi = fixMax ? top : Math.ceil(top / step) * step;
  if (hi <= lo) hi = lo + step;
  const ticks: number[] = [];
  const first = Math.ceil(lo / step - 1e-9);
  const last = Math.floor(hi / step + 1e-9);
  for (let i = first; i <= last; i++) ticks.push(roundTick(i * step));
  return { min: roundTick(lo), max: roundTick(hi), ticks };
}

/** Formatted tick labels, with consecutive duplicates dropped. */
export function axisTickLabels(
  ticks: number[],
  format: (value: number) => string,
): (string | null)[] {
  let previous: string | null = null;
  return ticks.map((tick) => {
    const label = format(tick);
    if (label === previous) return null;
    previous = label;
    return label;
  });
}

const X_LABEL_CHAR_W = 7;
const X_LABEL_GAP = 10;

export type XLabel = { index: number; x: number };

/**
 * X labels that fit without overlapping: greedy left to right on the
 * estimated label width, then the last label always wins its slot by
 * dropping any shown label it would collide with. Centers clamp inside
 * the viewBox so edge labels never clip.
 */
export function xLabelLayout(labels: string[], positions: number[]): XLabel[] {
  const items = labels.map((label, index) => {
    const width = Math.min(label.length * X_LABEL_CHAR_W, W - 4);
    const x = Math.min(
      W - width / 2 - 2,
      Math.max(width / 2 + 2, positions[index] ?? W / 2),
    );
    return { index, x, width };
  });
  const shown: typeof items = [];
  for (const item of items) {
    const previous = shown[shown.length - 1];
    if (
      !previous ||
      item.x - item.width / 2 >= previous.x + previous.width / 2 + X_LABEL_GAP
    ) {
      shown.push(item);
    }
  }
  const last = items[items.length - 1];
  if (last && !shown.includes(last)) {
    while (shown.length > 0) {
      const previous = shown[shown.length - 1];
      if (
        last.x - last.width / 2 >=
        previous.x + previous.width / 2 + X_LABEL_GAP
      ) {
        break;
      }
      shown.pop();
    }
    shown.push(last);
  }
  return shown.map(({ index, x }) => ({ index, x }));
}

export function BarChart({
  data,
  ariaLabel,
  formatValue = formatAxisValue,
  maxValue,
  showValues = false,
}: {
  data: ChartPoint[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  maxValue?: number;
  showValues?: boolean;
}) {
  const [active, setActive] = useState<Active>(null);
  const height = 210;
  const plotH = height - PAD_T - PAD_B;
  const dataMax = Math.max(
    1,
    maxValue ?? Math.max(0, ...data.map((d) => d.value)),
  );
  const axis = chartAxis(0, dataMax, true);
  const tickLabels = axisTickLabels(axis.ticks, formatValue);
  const slot = data.length > 0 ? (W - PAD_L - PAD_R) / data.length : 0;
  const barW = Math.max(4, Math.min(72, slot * 0.58));
  const xLabels = xLabelLayout(
    data.map((d) => d.label),
    data.map((_, i) => PAD_L + slot * i + slot / 2),
  );
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: chart tooltip dismiss on leave
    <div className="relative" onMouseLeave={() => setActive(null)}>
      <Tooltip active={active} height={height} />
      <svg
        viewBox={["0 0", W, height].join(" ")}
        className="block h-auto w-full"
        role="img"
        aria-label={ariaLabel}
      >
        {axis.ticks.map((v, i) => {
          const y = PAD_T + plotH - (v / axis.max) * plotH;
          return (
            <g key={v}>
              <line
                x1={PAD_L}
                x2={W - PAD_R}
                y1={y}
                y2={y}
                stroke="var(--border)"
                strokeWidth="1"
              />
              {tickLabels[i] ? (
                <text
                  x={PAD_L - 8}
                  y={y}
                  dy="3.5"
                  textAnchor="end"
                  fontSize="12"
                  fill="var(--muted-foreground)"
                >
                  {tickLabels[i]}
                </text>
              ) : null}
            </g>
          );
        })}
        {data.map((d, i) => {
          const cx = PAD_L + slot * i + slot / 2;
          const h = (Math.max(0, d.value) / axis.max) * plotH;
          const y = PAD_T + plotH - h;
          const text = d.tooltip ?? [d.label, formatValue(d.value)].join(" · ");
          const show = () => setActive({ x: cx, y, text });
          return (
            <g key={d.id ?? d.label}>
              {/* biome-ignore lint/a11y/useSemanticElements: SVG chart bar, no native element */}
              <rect
                x={cx - barW / 2}
                y={y}
                width={barW}
                height={Math.max(h, d.value > 0 ? 3 : 0)}
                rx="5"
                fill="var(--primary)"
                opacity={active?.text === text ? 1 : 0.82}
                tabIndex={0}
                role="button"
                aria-label={text}
                className="cursor-pointer outline-none focus:opacity-100"
                onMouseEnter={show}
                onFocus={show}
                onTouchStart={show}
                onClick={show}
              />
              {showValues && data.length <= 12 ? (
                <text
                  x={cx}
                  y={y - 6}
                  textAnchor="middle"
                  fontSize="13"
                  fontWeight="600"
                  fill="var(--foreground)"
                >
                  {formatValue(d.value)}
                </text>
              ) : null}
            </g>
          );
        })}
        {xLabels.map((label) => (
          <text
            key={data[label.index].id ?? label.index}
            x={label.x}
            y={height - 8}
            textAnchor="middle"
            fontSize="12"
            fill="var(--muted-foreground)"
          >
            {data[label.index].label}
          </text>
        ))}
      </svg>
    </div>
  );
}

export function LineChart({
  series,
  ariaLabel,
  formatValue = formatAxisValue,
  minValue,
  maxValue,
  targetValue,
  height = 210,
}: {
  series: ChartSeries[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  minValue?: number;
  maxValue?: number;
  targetValue?: number;
  height?: number;
}) {
  const [active, setActive] = useState<Active>(null);
  const values = series.flatMap((s) => s.points.map((p) => p.value));
  const count = Math.max(0, ...series.map((s) => s.points.length));
  const rawMin = minValue ?? Math.min(0, ...values);
  const rawMax = maxValue ?? Math.max(1, ...values, targetValue ?? 0);
  const axis = chartAxis(
    rawMin,
    rawMax,
    minValue !== undefined,
    maxValue !== undefined,
  );
  const { min, max } = axis;
  const tickLabels = axisTickLabels(axis.ticks, formatValue);
  const plotH = height - PAD_T - PAD_B;
  const x = (i: number) =>
    count <= 1
      ? (PAD_L + W - PAD_R) / 2
      : PAD_L + (i * (W - PAD_L - PAD_R)) / (count - 1);
  const y = (v: number) => PAD_T + plotH - ((v - min) / (max - min)) * plotH;
  const labels = series[0]?.points ?? [];
  const xLabels = xLabelLayout(
    labels.map((p) => p.label),
    labels.map((_, i) => x(i)),
  );
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: chart tooltip dismiss on leave
    <div className="relative" onMouseLeave={() => setActive(null)}>
      <Tooltip active={active} height={height} />
      <svg
        viewBox={["0 0", W, height].join(" ")}
        className="block h-auto w-full"
        role="img"
        aria-label={ariaLabel}
      >
        {axis.ticks.map((v, i) => (
          <g key={v}>
            <line
              x1={PAD_L}
              x2={W - PAD_R}
              y1={y(v)}
              y2={y(v)}
              stroke="var(--border)"
              strokeWidth="1"
            />
            {tickLabels[i] ? (
              <text
                x={PAD_L - 8}
                y={y(v)}
                dy="3.5"
                textAnchor="end"
                fontSize="12"
                fill="var(--muted-foreground)"
              >
                {tickLabels[i]}
              </text>
            ) : null}
          </g>
        ))}
        <line
          x1={PAD_L}
          x2={PAD_L}
          y1={PAD_T}
          y2={PAD_T + plotH}
          stroke="var(--border)"
        />
        {targetValue !== undefined ? (
          <line
            x1={PAD_L}
            x2={W - PAD_R}
            y1={y(targetValue)}
            y2={y(targetValue)}
            stroke="var(--pin)"
            strokeDasharray="6 5"
            strokeWidth="1.5"
          />
        ) : null}
        {series.map((s, si) => {
          const color = SERIES_COLORS[si % SERIES_COLORS.length];
          const pts = s.points
            .map((p, i) => [x(i), y(p.value)].join(","))
            .join(" ");
          return (
            <g key={s.name ?? si}>
              {s.points.length > 1 ? (
                <polyline
                  points={pts}
                  fill="none"
                  stroke={color}
                  strokeWidth={si === 0 ? 2.5 : 1.8}
                  strokeDasharray={s.dashed ? "6 5" : undefined}
                  strokeLinejoin="round"
                  strokeLinecap="round"
                />
              ) : null}
              {s.points.map((p, i) => {
                const text =
                  p.tooltip ??
                  [s.name, p.label, formatValue(p.value)]
                    .filter(Boolean)
                    .join(" · ");
                const show = () => setActive({ x: x(i), y: y(p.value), text });
                return (
                  <g key={p.id ?? p.label}>
                    {/* biome-ignore lint/a11y/useSemanticElements: SVG chart point, no native element */}
                    <circle
                      cx={x(i)}
                      cy={y(p.value)}
                      r="14"
                      fill="transparent"
                      tabIndex={0}
                      role="button"
                      aria-label={text}
                      className="cursor-pointer outline-none"
                      onMouseEnter={show}
                      onFocus={show}
                      onTouchStart={show}
                      onClick={show}
                    />
                    <circle
                      cx={x(i)}
                      cy={y(p.value)}
                      r={active?.text === text ? 6 : 4}
                      fill={color}
                      stroke="var(--card)"
                      strokeWidth="1.5"
                      pointerEvents="none"
                    />
                  </g>
                );
              })}
            </g>
          );
        })}
        {xLabels.map((label) => (
          <text
            key={labels[label.index].id ?? label.index}
            x={label.x}
            y={height - 8}
            textAnchor="middle"
            fontSize="12"
            fill="var(--muted-foreground)"
          >
            {labels[label.index].label}
          </text>
        ))}
      </svg>
    </div>
  );
}

export function Sparkline({
  data,
  ariaLabel,
  formatValue = formatAxisValue,
  minValue = 0,
  maxValue = 5,
}: {
  data: ChartPoint[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  minValue?: number;
  maxValue?: number;
}) {
  return (
    <LineChart
      series={[{ points: data }]}
      ariaLabel={ariaLabel}
      formatValue={formatValue}
      minValue={minValue}
      maxValue={maxValue}
      height={150}
    />
  );
}
