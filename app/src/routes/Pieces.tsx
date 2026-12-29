import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useSearchParams } from "react-router";

import { getPiecesOptions } from "@/client/@tanstack/react-query.gen";
import { PieceCard } from "@/components/cards";
import { Empty, PageHead, QueryState, useLang } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input, Label, Select } from "@/components/ui/input";
import { t, tn } from "@/lib/i18n";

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
                <PieceCard key={piece.id} piece={piece} frame="row" />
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
