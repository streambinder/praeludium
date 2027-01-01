import { useQuery } from "@tanstack/react-query";
import { ArrowLeft } from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router";

import { getReadinessOptions } from "@/client/@tanstack/react-query.gen";
import type { ConfWeek } from "@/client/types.gen";
import { AuditionCard, auditionTitle, PieceCard } from "@/components/cards";
import { Empty, PageHead, QueryState, useLang } from "@/components/shared";
import { Card } from "@/components/ui/card";
import { Progress } from "@/components/ui/input";
import { fmtDate, fmtNum, t, tn } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { statValue } from "./Diary";

/** Duration in compact form: 45m, 1:00h, 3:04h. */
function dur(minutes: number): string {
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}h`;
}

function Section({
  title,
  note,
  flush = false,
  children,
}: {
  title: string;
  note?: string;
  /** List section: rows run flush at the standard density. */
  flush?: boolean;
  children: React.ReactNode;
}) {
  if (flush) {
    return (
      <Card className="overflow-hidden">
        <div className="px-4 py-3">
          <h2 className="font-display text-xl font-semibold">{title}</h2>
          {note ? (
            <p className="mt-1 text-sm text-muted-foreground">{note}</p>
          ) : null}
        </div>
        <div className="border-t">{children}</div>
      </Card>
    );
  }
  return (
    <Card className="p-4 sm:p-5">
      <h2 className="font-display text-xl font-semibold">{title}</h2>
      {note ? (
        <p className="mt-1 text-sm text-muted-foreground">{note}</p>
      ) : null}
      <div className="mt-3">{children}</div>
    </Card>
  );
}

/** Stat row at the standard card density, px-4 py-3. */
function BarRow({
  name,
  pct,
  value,
  href,
}: {
  name: string;
  pct: number;
  value: string;
  href?: string;
}) {
  const label = href ? (
    <Link
      to={href}
      className="hover:text-primary hover:underline hover:underline-offset-4"
    >
      {name}
    </Link>
  ) : (
    name
  );
  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <span className="min-w-0 flex-1 text-sm font-medium break-words">
        {label}
      </span>
      <Progress value={pct} className="w-24 shrink-0 sm:w-40" />
      <span className="min-w-14 shrink-0 text-right text-sm font-medium whitespace-nowrap tabular-nums">
        {value}
      </span>
    </div>
  );
}

/**
 * Authored SVG confidence chart: hover, focus, and touch on
 * a point select it and the readout under the chart shows
 * its week and value immediately.
 */
function ConfChart({ weeks }: { weeks: ConfWeek[] }) {
  const [active, setActive] = useState(weeks.length - 1);
  const selected = weeks[Math.min(active, weeks.length - 1)];

  const W = 720;
  const H = 200;
  const left = 30;
  const right = W - 14;
  const top = 12;
  const bottom = H - 30;
  const x = (i: number) =>
    weeks.length === 1
      ? (left + right) / 2
      : left + (i * (right - left)) / (weeks.length - 1);
  const y = (v: number) => bottom - (v / 5) * (bottom - top);
  const points = weeks.map((w, i) => `${x(i)},${y(w.mean)}`).join(" ");
  const area = `${left},${bottom} ${points} ${x(weeks.length - 1)},${bottom}`;

  const readout = selected
    ? `${t("stats.week_tip", fmtDate(selected.monday))} — ${t("stats.conf_title")} ${fmtNum(selected.mean)}/5`
    : "";

  return (
    <div>
      <svg
        viewBox={`0 0 ${W} ${H}`}
        className="block h-auto w-full"
        role="img"
        aria-label={t("stats.conf_title")}
      >
        {[0, 1, 2, 3, 4, 5].map((v) => (
          <g key={v}>
            <line
              x1={left}
              x2={right}
              y1={y(v)}
              y2={y(v)}
              className="stroke-border"
              strokeWidth="1"
            />
            <text
              x={left - 6}
              y={y(v)}
              dy="3.5"
              textAnchor="end"
              className="fill-muted-foreground text-[11px] tabular-nums"
            >
              {v}
            </text>
          </g>
        ))}
        <polygon points={area} className="fill-primary/10" />
        <polyline
          points={points}
          fill="none"
          className="stroke-primary"
          strokeWidth="2.5"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        {weeks.map((week, i) => {
          const label = `${t("stats.week_tip", fmtDate(week.monday))} — ${t("stats.conf_title")} ${fmtNum(week.mean)}/5`;
          const isActive = i === Math.min(active, weeks.length - 1);
          return (
            <g key={week.monday}>
              {/* biome-ignore lint/a11y/useSemanticElements: SVG chart point, no native element */}
              <circle
                cx={x(i)}
                cy={y(week.mean)}
                r="16"
                fill="transparent"
                tabIndex={0}
                role="button"
                aria-label={label}
                className="cursor-pointer focus:outline-none"
                onMouseEnter={() => setActive(i)}
                onFocus={() => setActive(i)}
                onClick={() => setActive(i)}
                onTouchStart={() => setActive(i)}
              >
                <title>{label}</title>
              </circle>
              <circle
                cx={x(i)}
                cy={y(week.mean)}
                r={isActive ? 6 : 4}
                className={cn(
                  "pointer-events-none fill-card stroke-primary transition-all",
                )}
                strokeWidth={isActive ? 3 : 2}
              />
            </g>
          );
        })}
        <text
          x={x(0)}
          y={H - 8}
          textAnchor="middle"
          className="fill-muted-foreground text-[11px]"
        >
          {fmtDate(weeks[0].monday)}
        </text>
        {weeks.length > 1 ? (
          <text
            x={x(weeks.length - 1)}
            y={H - 8}
            textAnchor="middle"
            className="fill-muted-foreground text-[11px]"
          >
            {fmtDate(weeks[weeks.length - 1].monday)}
          </text>
        ) : null}
      </svg>
      <p aria-live="polite" className="mt-1 text-sm font-medium tabular-nums">
        {readout}
      </p>
    </div>
  );
}

export default function Readiness() {
  useLang();
  const { id } = useParams();
  const auditionId = Number(id) || 0;
  const query = useQuery(getReadinessOptions({ path: { id: auditionId } }));
  const data = query.data;

  if (!data) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }

  const a = data.audition;
  const when = data.past
    ? t("auditions.past_badge")
    : data.isToday
      ? t("readiness.today")
      : tn("readiness.days_left", data.daysLeft);

  return (
    <div>
      <PageHead
        title={t("ready.title")}
        subtitle={data.past ? undefined : when}
      />
      <div className="space-y-4">
        <AuditionCard audition={a} />

        <Section title={t("stats.cov_title")} note={t("stats.cov_note")} flush>
          <BarRow
            name={data.coverage.name || auditionTitle(a)}
            pct={data.coverage.pct}
            value={statValue(data.coverage, "coverage")}
          />
        </Section>

        <Section title={t("readiness.study_time")}>
          <div className="divide-y">
            <div className="flex items-center justify-between py-2 text-sm">
              <span>{t("readiness.total")}</span>
              <span className="font-display text-lg font-semibold tabular-nums">
                {dur(data.totalMinutes)}
              </span>
            </div>
            <div className="flex items-center justify-between py-2 text-sm">
              <span>{t("readiness.last7")}</span>
              <span className="font-display text-lg font-semibold tabular-nums">
                {dur(data.last7Minutes)}
              </span>
            </div>
          </div>
        </Section>

        {data.confWeeks.length > 0 ? (
          <Section title={t("stats.conf_title")} note={t("stats.conf_note")}>
            <ConfChart weeks={data.confWeeks} />
          </Section>
        ) : null}

        {data.tempoCount > 0 ? (
          <Section title={t("readiness.tempo_label")} flush>
            <BarRow
              name={t("readiness.tempo_label")}
              pct={(data.tempoAt / data.tempoCount) * 100}
              value={`${data.tempoAt}/${data.tempoCount}`}
            />
          </Section>
        ) : null}

        <Section title={t("mock.history")} flush>
          {data.mocks.length === 0 ? (
            <div className="px-4 py-3">
              <Empty>{t("mock.empty")}</Empty>
            </div>
          ) : (
            <div className="divide-y">
              {data.mocks.map((mock) => (
                <BarRow
                  key={mock.id}
                  name={`${fmtDate(mock.date)}${mock.roundName ? ` · ${mock.roundName}` : ""}`}
                  href={`/auditions/${a.id}/mock/${mock.id}`}
                  pct={mock.rated > 0 ? (mock.mean / 5) * 100 : 0}
                  value={
                    mock.rated > 0
                      ? t("mock.mean", fmtNum(mock.mean))
                      : t(
                          "mock.progress",
                          mock.rated,
                          mock.items.length - mock.skipped,
                        )
                  }
                />
              ))}
            </div>
          )}
          {data.lastMockMean != null ? (
            <p className="border-t px-4 py-3 text-sm text-muted-foreground tabular-nums">
              {t("mock.mean", fmtNum(data.lastMockMean))}
            </p>
          ) : null}
        </Section>

        {data.weakest.length > 0 ? (
          <Section title={t("readiness.weakest")} flush>
            <ul className="divide-y">
              {data.weakest.map((row) => (
                <PieceCard
                  key={row.pieceId}
                  frame="row"
                  title={row.title}
                  titleHref={`/diary/piece/${row.pieceId}`}
                  prep={row.prep / 100}
                  level={row.level}
                  kind={null}
                >
                  <Progress value={row.prep} />
                </PieceCard>
              ))}
            </ul>
          </Section>
        ) : null}
      </div>

      <p className="mt-6">
        <Link
          to={`/auditions/${a.id}`}
          className="inline-flex items-center gap-1.5 text-sm font-medium text-primary hover:underline hover:underline-offset-4"
        >
          <ArrowLeft aria-hidden="true" className="h-4 w-4" />
          {t("detail.back_to")}
        </Link>
      </p>
    </div>
  );
}
