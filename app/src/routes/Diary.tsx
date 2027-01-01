import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";

import { getDiaryOptions } from "@/client/@tanstack/react-query.gen";
import type { DistBand, PrepTile, StatRow } from "@/client/types.gen";
import { AuditionChip, auditionTitle, prepColor } from "@/components/cards";
import { BarChart, LineChart } from "@/components/charts";
import { Empty, PageHead, QueryState, useLang } from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/input";
import { fmtDate, fmtNum, t, tn } from "@/lib/i18n";
import { prepTileStyle } from "@/lib/prepmap";
import { cn } from "@/lib/utils";

export function dur(minutes: number): string {
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}h`;
}

/** The value label of a statistic row, from its structured numbers. */
export function statValue(row: StatRow, kind: "time" | "coverage"): string {
  if (kind === "coverage") {
    return `${row.touched}/${row.total} · ${row.pct}%`;
  }
  return dur(row.minutes);
}

/** The range label of a distribution band, from its minute edges. */
function bandLabel(band: DistBand): string {
  if (band.minMinutes === 0) return `< ${dur(band.maxMinutes)}`;
  return `${dur(band.minMinutes)}–${dur(band.maxMinutes)}`;
}

function PrepMap({
  tiles,
  className,
}: {
  tiles: PrepTile[];
  className?: string;
}) {
  const [active, setActive] = useState<string | null>(null);
  return (
    <div
      className={cn(
        "relative w-full overflow-hidden rounded-lg border bg-card",
        className,
      )}
      role="img"
      aria-label={t("prepmap.aria_all")}
      onMouseLeave={() => setActive(null)}
    >
      {active ? (
        <div
          role="status"
          className="pointer-events-none absolute top-2 left-2 z-10 max-w-[calc(100%-1rem)] rounded-md bg-foreground px-3 py-1.5 text-xs font-semibold text-background shadow-lg"
        >
          {active}
        </div>
      ) : null}
      {tiles.map((tile) => {
        const tooltip = [
          tile.label,
          t("prep.label", Math.round(tile.prep * 100)),
          tile.rated ? t("prepmap.tile_conf", fmtNum(tile.avgConf)) : "",
          t("prepmap.tile_difficulty", tile.difficulty),
        ]
          .filter(Boolean)
          .join(" · ");
        return (
          <Link
            key={tile.pieceId}
            to={`/diary/piece/${tile.pieceId}`}
            aria-label={tooltip}
            title={tooltip}
            onMouseEnter={() => setActive(tooltip)}
            onFocus={() => setActive(tooltip)}
            onTouchStart={() => setActive(tooltip)}
            className="absolute flex flex-col items-center justify-center gap-1 overflow-hidden p-1 text-center transition hover:brightness-95 focus-visible:z-10 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
            style={{
              ...prepTileStyle(tile),
              backgroundColor: prepColor(tile.level),
              color: tile.level >= 4 ? "#fffdf8" : "#211c15",
            }}
          >
            <span className="max-w-full text-[10px] leading-tight font-medium break-words sm:text-xs">
              {tile.label}
            </span>
            {tile.optional || tile.hidden > 0 ? (
              <span className="flex max-w-full flex-wrap justify-center gap-1">
                {tile.optional ? (
                  <span className="rounded-full bg-white/80 px-1.5 py-px text-[9px] font-semibold text-[#5a3d1e]">
                    {t("link.optional")}
                  </span>
                ) : null}
                {tile.hidden > 0 ? (
                  <span className="rounded-full bg-white/80 px-1.5 py-px text-[9px] font-semibold text-[#5a3d1e]">
                    {t("prepmap.hidden", tile.hidden)}
                  </span>
                ) : null}
              </span>
            ) : null}
          </Link>
        );
      })}
    </div>
  );
}

function StatRows({
  rows,
  kind,
}: {
  rows: StatRow[];
  kind: "time" | "coverage";
}) {
  return (
    <div className="space-y-3">
      {rows.map((row) => (
        <div
          key={row.name}
          className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 sm:grid-cols-[minmax(0,12rem)_minmax(0,1fr)_auto]"
        >
          <span
            className="min-w-0 truncate text-sm font-medium"
            title={row.name}
          >
            {row.name}
          </span>
          <span className="text-sm text-muted-foreground tabular-nums sm:order-3">
            {statValue(row, kind)}
          </span>
          <Progress
            value={row.pct}
            className="col-span-2 sm:order-2 sm:col-span-1"
          />
        </div>
      ))}
    </div>
  );
}

function StatCard({
  title,
  note,
  meta,
  children,
}: {
  title: string;
  note: string;
  meta?: string;
  children: React.ReactNode;
}) {
  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle>{title}</CardTitle>
          {meta ? (
            <span className="text-sm text-muted-foreground">{meta}</span>
          ) : null}
        </div>
        <p className="text-sm text-muted-foreground">{note}</p>
      </CardHeader>
      <CardContent>{children}</CardContent>
    </Card>
  );
}

export default function Diary() {
  useLang();
  const [params] = useSearchParams();
  const selectedRaw = params.get("c") ?? "";
  const selected = selectedRaw
    .split(",")
    .map(Number)
    .filter((n) => Number.isInteger(n) && n > 0);
  const page = Math.max(1, Number(params.get("page")) || 1);
  const query = useQuery({
    ...getDiaryOptions({
      query: { c: selectedRaw || undefined, page },
    }),
    // Previous data only keeps the filter chips mounted; the
    // lists below flush live instead of showing stale rows.
    placeholderData: keepPreviousData,
  });
  const flushing = query.isPlaceholderData;
  const settledFilter = useRef(selectedRaw);
  useEffect(() => {
    if (!flushing && query.data) settledFilter.current = selectedRaw;
  }, [flushing, query.data, selectedRaw]);
  const filterFlushing = flushing && settledFilter.current !== selectedRaw;

  if (!query.data || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;
  const stats = data.stats;
  const hasStats =
    stats.distPieces > 0 ||
    stats.weeks.length > 0 ||
    stats.auditions.length > 0 ||
    stats.coverage.length > 0 ||
    stats.confWeeks.length > 0 ||
    stats.weekCounts.length > 0;
  const diaryHref = (ids: number[], targetPage = 1) => {
    const next = new URLSearchParams();
    if (ids.length > 0) next.set("c", [...ids].sort((a, b) => a - b).join(","));
    if (targetPage > 1) next.set("page", String(targetPage));
    const qs = next.toString();
    return qs ? `/diary?${qs}` : "/diary";
  };

  return (
    <div className="space-y-6">
      <PageHead
        overline="diary.overline"
        title={t("nav.diary")}
        subtitle={t("diary.subtitle")}
      />

      {data.chips.length > 0 ? (
        <div className="flex flex-wrap gap-2">
          <Link to="/diary">
            <Badge variant={selected.length === 0 ? "default" : "outline"}>
              {t("diary.all")}
            </Badge>
          </Link>
          {data.chips.map((chip) => {
            const isSelected = selected.includes(chip.id);
            const next = isSelected
              ? selected.filter((id) => id !== chip.id)
              : [...selected, chip.id];
            return (
              <Link key={chip.id} to={diaryHref(next)}>
                <AuditionChip
                  audition={{ ...chip, name: auditionTitle(chip) }}
                  selected={isSelected}
                  inertPin
                  className="max-w-64"
                />
              </Link>
            );
          })}
        </div>
      ) : null}

      {filterFlushing ? <QueryState isPending error={null} /> : null}

      {!filterFlushing && data.prepMap.length > 0 ? (
        <section className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-display text-2xl font-semibold">
              {t("prepmap.title")}
            </h2>
            <span className="text-sm text-muted-foreground">
              {tn("prepmap.meta", data.prepMap.length)}
            </span>
          </div>
          <PrepMap
            tiles={data.prepMapMobile}
            className="aspect-[4/5] sm:hidden"
          />
          <PrepMap
            tiles={data.prepMap}
            className="hidden aspect-[16/8] sm:block"
          />
          <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <span className="flex gap-1" aria-hidden="true">
              {[0, 1, 2, 3, 4].map((level) => (
                <span
                  key={level}
                  className="h-3.5 w-3.5 rounded"
                  style={{ backgroundColor: prepColor(level) }}
                />
              ))}
            </span>
            <span>
              {t("prepmap.legend_diary")}
              <Link className="underline underline-offset-4" to="/pieces">
                {t("nav.pieces")}
              </Link>
            </span>
          </div>
        </section>
      ) : !filterFlushing && data.filtered ? (
        <Empty>{t("diary.no_pieces_filter")}</Empty>
      ) : null}

      {!filterFlushing && hasStats ? (
        <section className="space-y-4">
          <h2 className="font-display text-2xl font-semibold">
            {t("stats.title")}
          </h2>
          {stats.distPieces > 0 ? (
            <StatCard
              title={t("stats.dist_title")}
              note={t("stats.dist_note")}
              meta={tn("pieces.count", stats.distPieces)}
            >
              <BarChart
                ariaLabel={t("stats.dist_title")}
                showValues
                data={stats.dist.map((band) => ({
                  label: bandLabel(band),
                  value: band.count,
                  tooltip: `${band.count} · ${bandLabel(band)}`,
                }))}
              />
            </StatCard>
          ) : null}
          {stats.weeks.length > 0 ? (
            <StatCard
              title={t("stats.hours_title")}
              note={t("stats.hours_note")}
            >
              <LineChart
                ariaLabel={t("stats.hours_title")}
                formatValue={(v) => fmtNum(v)}
                series={[
                  {
                    name: t("stats.mean"),
                    points: stats.weeks.map((week) => ({
                      label: fmtDate(week.monday),
                      value: week.mean,
                      tooltip: `${t("stats.week_tip", fmtDate(week.monday))} — ${t("stats.mean")} ${fmtNum(week.mean)}h`,
                    })),
                  },
                  {
                    name: t("stats.p95"),
                    dashed: true,
                    points: stats.weeks.map((week) => ({
                      label: fmtDate(week.monday),
                      value: week.p95,
                      tooltip: `${t("stats.week_tip", fmtDate(week.monday))} — ${t("stats.p95")} ${fmtNum(week.p95)}h`,
                    })),
                  },
                  {
                    name: t("stats.p05"),
                    dashed: true,
                    points: stats.weeks.map((week) => ({
                      label: fmtDate(week.monday),
                      value: week.p05,
                      tooltip: `${t("stats.week_tip", fmtDate(week.monday))} — ${t("stats.p05")} ${fmtNum(week.p05)}h`,
                    })),
                  },
                ]}
              />
              <div className="mt-2 flex flex-wrap gap-4 text-xs text-muted-foreground">
                <span>{t("stats.mean")}</span>
                <span>{t("stats.p95")}</span>
                <span>{t("stats.p05")}</span>
              </div>
            </StatCard>
          ) : null}
          {stats.auditions.length > 0 ? (
            <StatCard title={t("stats.aud_title")} note={t("stats.aud_note")}>
              <StatRows rows={stats.auditions} kind="time" />
            </StatCard>
          ) : null}
          {stats.coverage.length > 0 ? (
            <StatCard title={t("stats.cov_title")} note={t("stats.cov_note")}>
              <StatRows rows={stats.coverage} kind="coverage" />
            </StatCard>
          ) : null}
          {stats.confWeeks.length > 0 ? (
            <StatCard title={t("stats.conf_title")} note={t("stats.conf_note")}>
              <LineChart
                ariaLabel={t("stats.conf_title")}
                formatValue={(v) => fmtNum(v)}
                minValue={0}
                maxValue={5}
                series={[
                  {
                    points: stats.confWeeks.map((week) => ({
                      label: fmtDate(week.monday),
                      value: week.mean,
                      tooltip: `${t("stats.week_tip", fmtDate(week.monday))} — ${t("stats.conf_title")} ${fmtNum(week.mean)}/5`,
                    })),
                  },
                ]}
              />
            </StatCard>
          ) : null}
          {stats.weekCounts.length > 0 ? (
            <StatCard
              title={t("stats.const_title")}
              note={t("stats.const_note")}
              meta={tn("stats.streak", stats.streak)}
            >
              <BarChart
                ariaLabel={t("stats.const_title")}
                maxValue={7}
                data={stats.weekCounts.map((week) => ({
                  label: fmtDate(week.monday),
                  value: week.days,
                  tooltip: `${t("stats.week_tip", fmtDate(week.monday))} · ${week.days}`,
                }))}
              />
            </StatCard>
          ) : null}
        </section>
      ) : null}

      <section className="space-y-3">
        {flushing ? (
          <QueryState isPending error={null} />
        ) : data.days.length === 0 ? (
          <Empty>{t("diary.no_days")}</Empty>
        ) : (
          <Card className="overflow-hidden">
            <ul className="divide-y">
              {data.days.map((day) => (
                <li key={day.date}>
                  <Link
                    to={`/diary/day/${day.date}`}
                    className="block px-4 py-3 transition hover:bg-secondary/50"
                  >
                    <div className="flex flex-wrap items-center gap-2">
                      <span
                        aria-hidden="true"
                        className="h-2.5 w-2.5 shrink-0 rounded-full bg-primary"
                      />
                      <span className="min-w-0 flex-1 font-medium">
                        {fmtDate(day.date)}
                      </span>
                      {day.minutes > 0 ? (
                        <>
                          <Badge variant="secondary">{dur(day.minutes)}</Badge>
                          <Badge variant="outline">
                            {tn("pieces.count", day.pieces)}
                          </Badge>
                        </>
                      ) : null}
                      {day.mocks > 0 && day.mockMean != null ? (
                        <Badge>
                          {t("mock.title")} ·{" "}
                          {t("mock.mean", fmtNum(day.mockMean))}/5
                        </Badge>
                      ) : null}
                    </div>
                  </Link>
                </li>
              ))}
            </ul>
          </Card>
        )}
        {!flushing && data.pages > 1 ? (
          <nav className="flex flex-wrap items-center justify-between gap-2 pt-2">
            {data.page > 1 ? (
              <Button
                asChild
                variant="secondary"
                size="sm"
                className="min-h-11"
              >
                <Link to={diaryHref(selected, data.page - 1)}>
                  {t("pager.prev")}
                </Link>
              </Button>
            ) : (
              <span />
            )}
            <span className="text-sm text-muted-foreground">
              {t("pager.page", data.page, data.pages)}
            </span>
            {data.page < data.pages ? (
              <Button
                asChild
                variant="secondary"
                size="sm"
                className="min-h-11"
              >
                <Link to={diaryHref(selected, data.page + 1)}>
                  {t("pager.next")}
                </Link>
              </Button>
            ) : (
              <span />
            )}
          </nav>
        ) : null}
      </section>
    </div>
  );
}
