import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";

import { getPiecesOptions } from "@/client/@tanstack/react-query.gen";
import type { Piece } from "@/client/types.gen";
import { Empty, PageHead, QueryState, useLang } from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input, Label, Select } from "@/components/ui/input";
import { fmtDate, type MessageKey, t, tn } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const LEVEL_BG = ["#ede9dc", "#dfe6cf", "#b7cda2", "#7ea26d", "#4c6b43"];

export function prepPct(prep: number): number {
  return Math.round(prep * 100);
}

/** Preparation dot with percentage tooltip (hover, focus, tap). */
export function PrepPin({
  prep,
  level,
  className,
  align = "right",
}: {
  prep: number;
  level: number;
  className?: string;
  /** Tooltip side: pins at the left edge open rightward. */
  align?: "left" | "right";
}) {
  const label = t("prep.label", prepPct(prep));
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className={cn(
        "group relative inline-flex shrink-0 cursor-pointer items-center rounded-full p-0.5",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="block h-2.5 w-2.5 rounded-full shadow-[inset_0_0_0_1px_rgb(33_28_21/22%)]"
        style={{ backgroundColor: LEVEL_BG[Math.min(4, Math.max(0, level))] }}
      />
      <span
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute bottom-full z-40 mb-1.5 rounded-full",
          align === "left" ? "left-0" : "right-0",
          "bg-foreground px-2 py-1 text-[11px] leading-none font-semibold whitespace-nowrap text-background shadow",
          "translate-y-0.5 opacity-0 transition group-hover:translate-y-0 group-hover:opacity-100",
          "group-focus-visible:translate-y-0 group-focus-visible:opacity-100",
          "group-focus:translate-y-0 group-focus:opacity-100",
        )}
      >
        {label}
      </span>
    </button>
  );
}

function kindLabel(kind: string): string {
  return t(`kind.${kind}` as MessageKey);
}

function PieceRow({ piece }: { piece: Piece }) {
  const upcoming = piece.auditions
    .filter((a) => !a.past)
    .sort((a, b) => a.date.localeCompare(b.date))[0];
  return (
    <li className="flex gap-3 px-4 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex items-start gap-2">
          <PrepPin prep={piece.prep} level={piece.level} className="mt-0.5" />
          <p className="min-w-0 flex-1 leading-snug font-medium break-words">
            <Link
              to={`/diary/piece/${piece.id}`}
              className="hover:text-primary hover:underline hover:underline-offset-4"
            >
              {piece.composer} — {piece.work}
            </Link>
          </p>
          {!piece.hasActive ? (
            <Badge variant="muted" className="shrink-0">
              {t("pieces.no_active")}
            </Badge>
          ) : null}
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 pl-6 text-sm text-muted-foreground">
          <Badge variant="secondary">{kindLabel(piece.kind)}</Badge>
          {piece.movement ? <span>{piece.movement}</span> : null}
        </div>
        {piece.auditions.length > 0 ? (
          <div className="mt-2 flex flex-wrap gap-1.5 pl-6">
            {piece.auditions.map((a) => (
              <Badge
                key={a.id}
                variant={a.past ? "muted" : "outline"}
                className="max-w-full gap-1 pr-1.5"
              >
                <span className="truncate">{a.name}</span>
                <PrepPin prep={a.prep} level={a.level} />
              </Badge>
            ))}
          </div>
        ) : null}
      </div>
      <div className="shrink-0 text-right">
        <p className="font-display text-xl leading-none font-semibold tabular-nums">
          {prepPct(piece.prep)}
          <span className="text-sm text-muted-foreground">%</span>
        </p>
        {upcoming ? (
          <p className="mt-1 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
            {fmtDate(upcoming.date)}
          </p>
        ) : null}
      </div>
    </li>
  );
}

function pageWindow(page: number, pages: number): (number | "…")[] {
  if (pages <= 7) return Array.from({ length: pages }, (_, i) => i + 1);
  const wanted = [1, page - 1, page, page + 1, pages].filter(
    (n, i, all) => n >= 1 && n <= pages && all.indexOf(n) === i,
  );
  const out: (number | "…")[] = [];
  for (const n of wanted.sort((a, b) => a - b)) {
    const prev = out[out.length - 1];
    if (typeof prev === "number" && n - prev > 1) out.push("…");
    out.push(n);
  }
  return out;
}

export default function Pieces() {
  useLang();
  const [params, setParams] = useSearchParams();
  const q = params.get("q") ?? "";
  const audition = Number(params.get("audition") ?? 0) || 0;
  const kind = params.get("kind") ?? "";
  const page = Math.max(1, Number(params.get("page") ?? 1) || 1);

  const [search, setSearch] = useState(q);
  const searchRef = useRef<HTMLInputElement>(null);
  // Sync from the URL (back/forward, shared link) without
  // clobbering text while the user is typing in the field.
  useEffect(() => {
    if (document.activeElement !== searchRef.current) setSearch(q);
  }, [q]);

  const update = useCallback(
    (patch: Record<string, string>, replace = false) => {
      const next = new URLSearchParams(params);
      for (const [key, value] of Object.entries(patch)) {
        if (value) next.set(key, value);
        else next.delete(key);
      }
      setParams(next, { replace });
    },
    [params, setParams],
  );

  // Typing searches live (debounced) and resets to page 1;
  // the URL stays the single source of filter state.
  useEffect(() => {
    if (search.trim() === q) return;
    const id = setTimeout(
      () => update({ q: search.trim(), page: "" }, true),
      300,
    );
    return () => clearTimeout(id);
  }, [search, q, update]);

  const query = useQuery({
    ...getPiecesOptions({
      query: {
        q: q || undefined,
        audition: audition || undefined,
        kind: kind || undefined,
        page,
      },
    }),
    // Previous data only keeps the filter options mounted; the
    // list below flushes live instead of showing stale rows.
    placeholderData: keepPreviousData,
  });
  const data = query.data;
  const flushing = query.isPlaceholderData;

  const goPage = (next: number) => {
    update({ page: next > 1 ? String(next) : "" });
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  return (
    <div className="overflow-x-clip">
      <PageHead
        overline="pieces.overline"
        title={t("pieces.title")}
        subtitle={
          data && !flushing ? tn("pieces.subtitle", data.total) : undefined
        }
      />

      <Card className="mb-4 p-4">
        <form
          className="grid gap-3 sm:grid-cols-[1fr_auto_auto_auto] sm:items-end"
          onSubmit={(e) => {
            e.preventDefault();
            update({ q: search.trim(), page: "" });
          }}
        >
          <div className="min-w-0">
            <Label htmlFor="pieces-search">{t("pieces.search")}</Label>
            <div className="relative mt-1">
              <Search
                aria-hidden="true"
                className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted-foreground"
              />
              <Input
                ref={searchRef}
                id="pieces-search"
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t("pieces.search_ph")}
                enterKeyHint="search"
                className="pl-9"
              />
            </div>
          </div>
          <div>
            <Label htmlFor="pieces-audition">
              {t("pieces.filter_audition")}
            </Label>
            <Select
              id="pieces-audition"
              value={String(audition)}
              onChange={(e) =>
                update({
                  audition: e.target.value === "0" ? "" : e.target.value,
                  page: "",
                })
              }
              className="mt-1 sm:w-48"
            >
              <option value="0">{t("filter.all")}</option>
              {(data?.auditions ?? []).map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </Select>
          </div>
          <div>
            <Label htmlFor="pieces-kind">{t("field.kind")}</Label>
            <Select
              id="pieces-kind"
              value={kind}
              onChange={(e) => update({ kind: e.target.value, page: "" })}
              className="mt-1 sm:w-40"
            >
              <option value="">{t("filter.all")}</option>
              <option value="excerpt">{t("kind.excerpts_plural")}</option>
              <option value="solo">{t("kind.solos_plural")}</option>
            </Select>
          </div>
          <Button type="submit" variant="secondary">
            {t("pieces.filter")}
          </Button>
        </form>
      </Card>

      {query.error ? (
        <QueryState isPending={false} error={query.error} />
      ) : !data || flushing ? (
        <QueryState isPending error={null} />
      ) : data.pieces.length === 0 ? (
        <Empty>{t("pieces.empty_filtered")}</Empty>
      ) : (
        <>
          <p className="mb-2 text-sm text-muted-foreground" aria-live="polite">
            {tn("pieces.count", data.total)}
          </p>
          <Card className="overflow-visible">
            <ul className="divide-y">
              {data.pieces.map((piece) => (
                <PieceRow key={piece.id} piece={piece} />
              ))}
            </ul>
          </Card>
          {data.pages > 1 ? (
            <nav
              aria-label={t("pager.page", data.page, data.pages)}
              className="mt-4 flex flex-wrap items-center justify-center gap-1.5"
            >
              <Button
                type="button"
                variant="secondary"
                size="sm"
                disabled={data.page <= 1}
                onClick={() => goPage(data.page - 1)}
              >
                <ChevronLeft aria-hidden="true" />
                {t("pager.prev")}
              </Button>
              {pageWindow(data.page, data.pages).map((n, i) =>
                n === "…" ? (
                  <span
                    // biome-ignore lint/suspicious/noArrayIndexKey: static ellipsis slot
                    key={`gap-${i}`}
                    className="px-1 text-muted-foreground"
                    aria-hidden="true"
                  >
                    …
                  </span>
                ) : (
                  <Button
                    key={n}
                    type="button"
                    size="sm"
                    variant={n === data.page ? "default" : "ghost"}
                    aria-current={n === data.page ? "page" : undefined}
                    onClick={() => goPage(n)}
                    className="min-w-9 tabular-nums"
                  >
                    {n}
                  </Button>
                ),
              )}
              <span className="mx-1 text-sm text-muted-foreground tabular-nums">
                {t("pager.page", data.page, data.pages)}
              </span>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                disabled={data.page >= data.pages}
                onClick={() => goPage(data.page + 1)}
              >
                {t("pager.next")}
                <ChevronRight aria-hidden="true" />
              </Button>
            </nav>
          ) : null}
        </>
      )}
    </div>
  );
}
