import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { GripVertical, History } from "lucide-react";
import { useRef, useState } from "react";

import {
  getAuditionsOptions,
  getAuditionsQueryKey,
  getSettingsQueryKey,
  getTodayQueryKey,
  putAuditionsOrderMutation,
} from "@/client/@tanstack/react-query.gen";
import type { AuditionRow, AuditionsPage } from "@/client/types.gen";
import { AuditionCard, auditionTitle, BADGE_PALETTE } from "@/components/cards";
import {
  Empty,
  errorMessage,
  PageHead,
  QueryState,
  useLang,
} from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  dropIndex,
  priorityWeight,
  type RowRect,
  reorder,
  shiftOffset,
} from "@/lib/drag";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

interface DragState {
  id: number;
  /** Enrolled rows only: the reorderable subsequence. */
  rows: AuditionRow[];
  rects: RowRect[];
  start: number;
  target: number;
  slot: number;
}

export default function Auditions() {
  useLang();
  const queryClient = useQueryClient();
  const [allInstruments, setAllInstruments] = useState(false);
  const auditionsOptions = allInstruments
    ? getAuditionsOptions({ query: { all: true } })
    : getAuditionsOptions();
  const query = useQuery(auditionsOptions);
  const data = query.data;

  const [draggingId, setDraggingId] = useState<number | null>(null);
  const [armedId, setArmedId] = useState<number | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const pointerRef = useRef<{
    id: number;
    startY: number;
    moved: boolean;
  } | null>(null);
  const cardRefs = useRef(new Map<number, HTMLElement>());

  const orderMutation = useMutation({
    ...putAuditionsOrderMutation(),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: getAuditionsQueryKey(),
      });
      void queryClient.invalidateQueries({ queryKey: getTodayQueryKey() });
      void queryClient.invalidateQueries({
        queryKey: getSettingsQueryKey(),
      });
    },
    onError: () => {
      void queryClient.invalidateQueries({
        queryKey: getAuditionsQueryKey(),
      });
    },
  });

  /** Optimistic commit: enrolled reordered, unenrolled keep
   * their place below, weights re-derived by position. */
  const commitOrder = (enrolled: AuditionRow[]) => {
    if (!data) return;
    const unenrolled = data.upcoming.filter((r) => !r.audition.enrolled);
    const upcoming = [
      ...enrolled.map((row, i) => ({
        ...row,
        audition: { ...row.audition, weight: priorityWeight(i) },
      })),
      ...unenrolled,
    ];
    queryClient.setQueryData<AuditionsPage>(auditionsOptions.queryKey, {
      ...data,
      upcoming,
    });
    orderMutation.mutate({
      body: { order: enrolled.map((r) => r.audition.id) },
    });
  };

  const enrolledRows = () =>
    (data?.upcoming ?? []).filter((r) => r.audition.enrolled);

  const beginDrag = (id: number): DragState | null => {
    const rows = enrolledRows();
    const start = rows.findIndex((r) => r.audition.id === id);
    if (start < 0) return null;
    const rects = rows.map((r) => {
      const el = cardRefs.current.get(r.audition.id);
      const rect = el?.getBoundingClientRect();
      return { top: rect?.top ?? 0, height: rect?.height ?? 0 };
    });
    const gap =
      start + 1 < rows.length
        ? rects[start + 1].top - (rects[start].top + rects[start].height)
        : start > 0
          ? rects[start].top - (rects[start - 1].top + rects[start - 1].height)
          : 0;
    const drag: DragState = {
      id,
      rows,
      rects,
      start,
      target: start,
      slot: rects[start].height + gap,
    };
    dragRef.current = drag;
    setDraggingId(id);
    return drag;
  };

  /** Shift siblings aside to open the drop slot. Transforms
   * go straight to the DOM: the list never reflows mid-drag. */
  const shift = (target: number) => {
    const drag = dragRef.current;
    if (!drag) return;
    drag.target = target;
    drag.rows.forEach((row, index) => {
      if (row.audition.id === drag.id) return;
      const el = cardRefs.current.get(row.audition.id);
      if (!el) return;
      const dy = shiftOffset(index, drag.start, target, drag.slot);
      el.style.transition = "transform 180ms ease";
      el.style.transform = dy ? `translateY(${dy}px)` : "";
    });
  };

  const clearTransforms = () => {
    for (const el of cardRefs.current.values()) {
      el.style.transform = "";
      el.style.transition = "";
    }
  };

  const finishDrag = (commit: boolean) => {
    const drag = dragRef.current;
    dragRef.current = null;
    setDraggingId(null);
    setArmedId(null);
    clearTransforms();
    if (!drag || !commit || drag.target === drag.start) return;
    commitOrder(reorder(drag.rows, drag.start, drag.target));
  };

  const moveByKeyboard = (id: number, delta: number) => {
    const rows = enrolledRows();
    const from = rows.findIndex((r) => r.audition.id === id);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= rows.length) return;
    // FLIP: record tops, commit, invert, then release.
    const before = new Map(
      rows.map((r) => [
        r.audition.id,
        cardRefs.current.get(r.audition.id)?.getBoundingClientRect().top ?? 0,
      ]),
    );
    commitOrder(reorder(rows, from, to));
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        for (const row of rows) {
          const el = cardRefs.current.get(row.audition.id);
          if (!el) continue;
          const dy =
            (before.get(row.audition.id) ?? 0) - el.getBoundingClientRect().top;
          if (!dy) continue;
          el.style.transition = "none";
          el.style.transform = `translateY(${dy}px)`;
          requestAnimationFrame(() => {
            el.style.transition = "transform 180ms ease";
            el.style.transform = "";
          });
        }
      });
    });
  };

  const renderRow = (row: AuditionRow, past: boolean) => {
    const a = row.audition;
    return (
      <AuditionCard
        key={a.id}
        audition={a}
        frame="row"
        past={past}
        ref={(el: HTMLElement | null) => {
          if (el) cardRefs.current.set(a.id, el);
          else cardRefs.current.delete(a.id);
        }}
        draggable={!past && a.enrolled && armedId === a.id}
        onDragStart={(e) => {
          if (!beginDrag(a.id)) return;
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", String(a.id));
        }}
        onDragEnd={() => {
          if (dragRef.current) finishDrag(false);
        }}
        className={cn(
          "bg-card first:rounded-t-lg last:rounded-b-lg",
          draggingId === a.id &&
            "relative z-10 shadow-lg ring-2 ring-primary/40",
        )}
        leading={
          !past && a.enrolled ? (
            <button
              type="button"
              aria-label={t("auditions.drag_handle", auditionTitle(a))}
              title={t("auditions.drag_handle", auditionTitle(a))}
              className={cn(
                "-ml-1 shrink-0 cursor-grab touch-none rounded-md p-1 text-muted-foreground",
                "hover:bg-accent hover:text-foreground active:cursor-grabbing",
                "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
              )}
              onMouseDown={() => setArmedId(a.id)}
              onMouseUp={() => {
                if (!dragRef.current) setArmedId(null);
              }}
              onPointerDown={(e) => {
                if (e.pointerType === "mouse") return;
                if (!beginDrag(a.id)) return;
                pointerRef.current = {
                  id: e.pointerId,
                  startY: e.clientY,
                  moved: false,
                };
                e.currentTarget.setPointerCapture(e.pointerId);
                e.preventDefault();
              }}
              onPointerMove={(e) => {
                const pointer = pointerRef.current;
                const drag = dragRef.current;
                if (!pointer || !drag || e.pointerId !== pointer.id) return;
                const dy = e.clientY - pointer.startY;
                if (!pointer.moved && Math.abs(dy) < 6) return;
                pointer.moved = true;
                const el = cardRefs.current.get(drag.id);
                if (el) {
                  el.style.transition = "none";
                  el.style.transform = `translateY(${dy}px)`;
                }
                shift(dropIndex(drag.rects, e.clientY, drag.start));
              }}
              onPointerUp={(e) => {
                const pointer = pointerRef.current;
                if (!pointer || e.pointerId !== pointer.id) return;
                pointerRef.current = null;
                finishDrag(pointer.moved);
              }}
              onPointerCancel={(e) => {
                const pointer = pointerRef.current;
                if (!pointer || e.pointerId !== pointer.id) return;
                pointerRef.current = null;
                finishDrag(false);
              }}
              onKeyDown={(e) => {
                if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
                e.preventDefault();
                moveByKeyboard(a.id, e.key === "ArrowUp" ? -1 : 1);
              }}
            >
              <GripVertical aria-hidden="true" className="h-5 w-5" />
            </button>
          ) : undefined
        }
      />
    );
  };

  const enrolled = enrolledRows();
  const future = (data?.upcoming ?? []).filter((r) => !r.audition.enrolled);

  const renderSection = (title: string, rows: AuditionRow[], past: boolean) =>
    rows.length === 0 ? null : (
      <section className="mt-8">
        <div className="mb-3 flex items-baseline gap-2">
          <h2 className="font-display text-xl font-semibold">{title}</h2>
          <span className="text-sm text-muted-foreground tabular-nums">
            {rows.length}
          </span>
        </div>
        <Card>
          <ul className="divide-y">
            {rows.map((row) => renderRow(row, past))}
          </ul>
        </Card>
      </section>
    );

  return (
    <div className="overflow-x-clip">
      <PageHead overline="auditions.overline" title={t("nav.auditions")} />
      <p className="-mt-3 mb-2 text-sm text-muted-foreground">
        {t("auditions.intro_a")}
        <Badge
          variant="secondary"
          className={cn("gap-1 align-middle", BADGE_PALETTE.past)}
        >
          <History aria-hidden="true" className="h-3 w-3" />
          {t("auditions.past_badge")}
        </Badge>{" "}
        {t("auditions.intro_b")}
      </p>
      <p className="mb-4 text-sm text-muted-foreground">
        {t("auditions.drag_hint")}
      </p>

      <fieldset className="mb-4 flex gap-2" aria-label={t("nav.auditions")}>
        <Button
          type="button"
          size="sm"
          variant={allInstruments ? "outline" : "default"}
          aria-pressed={!allInstruments}
          onClick={() => setAllInstruments(false)}
        >
          {t("auditions.my_instruments")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant={allInstruments ? "default" : "outline"}
          aria-pressed={allInstruments}
          onClick={() => setAllInstruments(true)}
        >
          {t("auditions.all_instruments")}
        </Button>
      </fieldset>

      {orderMutation.isError ? (
        <div
          role="alert"
          className="mb-4 rounded-lg border border-destructive/40 bg-card p-4 text-sm"
        >
          {errorMessage(orderMutation.error)}
        </div>
      ) : null}

      {!data ? (
        <QueryState isPending={query.isPending} error={query.error} />
      ) : (
        <>
          {/* biome-ignore lint/a11y/noStaticElementInteractions: HTML5 drop zone; keyboard reorder lives on the handles */}
          <div
            onDragOver={(e) => {
              const drag = dragRef.current;
              if (!drag) return;
              e.preventDefault();
              e.dataTransfer.dropEffect = "move";
              shift(dropIndex(drag.rects, e.clientY, drag.start));
            }}
            onDrop={(e) => {
              if (!dragRef.current) return;
              e.preventDefault();
              finishDrag(true);
            }}
          >
            {enrolled.length === 0 ? (
              future.length === 0 ? (
                <Empty>{t("auditions.none_upcoming")}</Empty>
              ) : null
            ) : (
              <Card>
                <ul className="divide-y">
                  {enrolled.map((row) => renderRow(row, false))}
                </ul>
              </Card>
            )}
          </div>

          {renderSection(t("auditions.future_title"), future, false)}
          {renderSection(t("auditions.past_title"), data.past, true)}
        </>
      )}
    </div>
  );
}
