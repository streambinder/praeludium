import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  History,
} from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router";

import {
  getAuditionOptions,
  getAuditionQueryKey,
  getAuditionsQueryKey,
  getTodayQueryKey,
  putEnrollmentMutation,
} from "@/client/@tanstack/react-query.gen";
import type { Piece, PrepTile } from "@/client/types.gen";
import {
  BADGE_PALETTE,
  PieceCard,
  PrepPin,
  prepColor,
  prepPct,
} from "@/components/cards";
import { Empty, errorMessage, QueryState, useLang } from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { fmtDate, fmtNum, t, tn } from "@/lib/i18n";
import { prepTileStyle } from "@/lib/prepmap";
import { cn } from "@/lib/utils";

/**
 * Leader of a choice cluster: the member with the unique
 * highest preparation above zero. None on a tie or all-zero,
 * so every member shows instead (backend cluster rule).
 */
function clusterLeaderIndex(preps: number[]): number | null {
  const best = Math.max(...preps, Number.NEGATIVE_INFINITY);
  if (!(best > 0)) return null;
  const leaders = preps
    .map((prep, i) => (prep === best ? i : -1))
    .filter((i) => i >= 0);
  return leaders.length === 1 ? leaders[0] : null;
}

function linkOf(piece: Piece, auditionId: number) {
  return piece.auditions.find((a) => a.id === auditionId);
}

/**
 * The standard piece card for a piece linked to this
 * audition: excerpt and note come from this audition's
 * link, round, optional and hidden badges ride the
 * badges slot, segment labels the meta slot.
 */
function LinkedPieceCard({
  piece,
  auditionId,
  hidden = 0,
  frame,
}: {
  piece: Piece;
  auditionId: number;
  hidden?: number;
  frame?: "card" | "row";
}) {
  const link = linkOf(piece, auditionId);
  const badges =
    link?.roundName || link?.optional || hidden > 0 ? (
      <>
        {link?.roundName ? <Badge>{link.roundName}</Badge> : null}
        {link?.optional ? (
          <Badge variant="outline">{t("link.optional")}</Badge>
        ) : null}
        {hidden > 0 ? (
          <Badge variant="muted">{t("prepmap.hidden", hidden)}</Badge>
        ) : null}
      </>
    ) : undefined;
  return (
    <PieceCard
      frame={frame}
      piece={piece}
      excerpt={link?.excerpt ?? ""}
      note={link?.note ?? ""}
      badges={badges}
      meta={
        link && link.segmentLabels.length > 0 ? (
          <p>
            {t("segment.parts")}: {link.segmentLabels.join(", ")}
          </p>
        ) : undefined
      }
    />
  );
}

/** One pool card: when the cluster rule singles out a
 * leader it carries the card and the rest stay behind a
 * +N hidden toggle; without a leader every member shows
 * as a subcard. */
function PoolCard({ piece, auditionId }: { piece: Piece; auditionId: number }) {
  const [expanded, setExpanded] = useState(false);
  const leader = clusterLeaderIndex(piece.pool.map((m) => m.prep));
  if (leader === null) {
    return (
      <li className="bg-secondary/40 px-3 py-3">
        <div className="space-y-3">
          {piece.pool.map((member) => (
            <LinkedPieceCard
              key={member.id}
              piece={member}
              auditionId={auditionId}
            />
          ))}
        </div>
      </li>
    );
  }
  const hidden = piece.pool.filter((_, i) => i !== leader);
  return (
    <li>
      <LinkedPieceCard
        frame="row"
        piece={piece.pool[leader]}
        auditionId={auditionId}
        hidden={expanded ? 0 : hidden.length}
      />
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
        className="ml-2"
      >
        {t("prepmap.hidden", hidden.length)}
        {expanded ? (
          <ChevronUp aria-hidden="true" />
        ) : (
          <ChevronDown aria-hidden="true" />
        )}
      </Button>
      {expanded ? (
        <div className="mx-3 mb-3 space-y-3 rounded-lg bg-secondary/40 p-3">
          {hidden.map((member) => (
            <LinkedPieceCard
              key={member.id}
              piece={member}
              auditionId={auditionId}
            />
          ))}
        </div>
      ) : null}
    </li>
  );
}

function tileTitle(tile: PrepTile): string {
  const parts = [tile.label.replace(/\n/g, " ")];
  parts.push(
    tile.rated
      ? t("prepmap.tile_conf", fmtNum(tile.avgConf))
      : t("conf.unrated"),
  );
  parts.push(t("prep.label", prepPct(tile.prep)));
  parts.push(t("prepmap.tile_difficulty", tile.difficulty));
  if (tile.optional) parts.push(t("link.optional"));
  if (tile.hidden > 0) parts.push(t("prepmap.hidden", tile.hidden));
  return parts.join(" · ");
}

function PrepMap({ tiles, mobile }: { tiles: PrepTile[]; mobile?: boolean }) {
  return (
    <section
      aria-label={t("prepmap.aria_audition")}
      className={cn(
        "relative w-full overflow-hidden rounded-lg border bg-card",
        mobile ? "aspect-[4/5] sm:hidden" : "hidden aspect-[16/10] sm:block",
      )}
    >
      {tiles.map((tile) => (
        <Link
          key={`${tile.pieceId}-${tile.x}-${tile.y}`}
          to={`/diary/piece/${tile.pieceId}`}
          title={tileTitle(tile)}
          aria-label={tileTitle(tile)}
          className={cn(
            "group absolute flex flex-col items-center justify-center gap-1 overflow-hidden p-1 text-center",
            "transition hover:z-10 hover:brightness-95 focus-visible:z-10 focus-visible:outline-none",
            "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
            tile.level >= 3 ? "text-[#fffcf0]" : "text-[#211c15]",
          )}
          style={{
            ...prepTileStyle(tile),
            backgroundColor: prepColor(tile.level),
          }}
        >
          <span className="line-clamp-3 text-[11px] leading-tight font-medium break-words whitespace-pre-line sm:text-xs">
            {tile.label}
          </span>
          {tile.optional || tile.hidden > 0 ? (
            <span className="flex flex-wrap justify-center gap-1">
              {tile.optional ? (
                <span className="rounded-full border border-current/30 bg-white/70 px-1.5 py-px text-[10px] leading-tight font-semibold text-[#5a3d1e]">
                  {t("link.optional")}
                </span>
              ) : null}
              {tile.hidden > 0 ? (
                <span className="rounded-full border border-current/30 bg-white/70 px-1.5 py-px text-[10px] leading-tight font-semibold text-[#5a3d1e]">
                  {t("prepmap.hidden", tile.hidden)}
                </span>
              ) : null}
            </span>
          ) : null}
        </Link>
      ))}
    </section>
  );
}

function urlTail(url: string): string {
  try {
    const parsed = new URL(url);
    return `${parsed.hostname}${parsed.pathname === "/" ? "" : parsed.pathname}`;
  } catch {
    return url;
  }
}

export default function AuditionDetail() {
  useLang();
  const { id } = useParams();
  const auditionId = Number(id) || 0;
  const queryClient = useQueryClient();
  const query = useQuery(getAuditionOptions({ path: { id: auditionId } }));
  const data = query.data;

  const enrollment = useMutation({
    ...putEnrollmentMutation(),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: getAuditionQueryKey({ path: { id: auditionId } }),
      });
      void queryClient.invalidateQueries({
        queryKey: getAuditionsQueryKey(),
      });
      void queryClient.invalidateQueries({ queryKey: getTodayQueryKey() });
    },
  });

  if (!data) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }

  const a = data.audition;

  // Rounds in first-appearance order, from the piece links;
  // pieces without a round keep the plain linked list.
  const rounds: string[] = [];
  for (const piece of data.pieces) {
    const members = piece.pool.length > 0 ? piece.pool : [piece];
    for (const member of members) {
      const name = linkOf(member, a.id)?.roundName;
      if (name && !rounds.includes(name)) rounds.push(name);
    }
  }
  const inRound = (piece: Piece, round: string) => {
    const members = piece.pool.length > 0 ? piece.pool : [piece];
    return members.some((m) => linkOf(m, a.id)?.roundName === round);
  };
  const unrounded = data.pieces.filter(
    (p) => !rounds.some((round) => inRound(p, round)),
  );

  const renderPiece = (piece: Piece) =>
    piece.pool.length > 0 ? (
      <PoolCard key={piece.id} piece={piece} auditionId={a.id} />
    ) : (
      <LinkedPieceCard
        frame="row"
        key={piece.id}
        piece={piece}
        auditionId={a.id}
      />
    );

  return (
    <div className="overflow-x-clip">
      <header className="mb-5">
        <p className="text-xs font-semibold tracking-[0.18em] text-primary uppercase">
          {t("nav.auditions")}
        </p>
        <h1 className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-2 font-display text-3xl font-semibold tracking-tight break-words sm:text-4xl">
          <PrepPin prep={a.prep} level={a.level} align="left" />
          <span className="min-w-0">{a.name}</span>
          {data.past ? (
            <Badge
              variant="secondary"
              className={cn("gap-1", BADGE_PALETTE.past)}
            >
              <History aria-hidden="true" className="h-3 w-3" />
              {t("auditions.past_badge")}
            </Badge>
          ) : a.enrolled ? (
            <Badge
              variant="secondary"
              className={cn("gap-1", BADGE_PALETTE.enrolled)}
            >
              <Check aria-hidden="true" className="h-3 w-3" />
              {t("auditions.enrolled_badge")}
            </Badge>
          ) : null}
        </h1>
        <p className="mt-2 text-sm text-muted-foreground">
          {a.theaterName}
          {a.city ? <> · {a.city}</> : null}
        </p>
        <p className="text-sm text-muted-foreground">
          {t("audition.date_label", fmtDate(a.date))}
          {a.enrolled ? <> · {t("audition.priority_label", a.weight)}</> : null}
          {" · "}
          {tn("pieces.linked", data.pieceCount)}
          {" · "}
          {tn("resources.count", data.links.length)}
        </p>
        {!data.past ? (
          <div className="mt-3">
            <Button
              type="button"
              variant={a.enrolled ? "secondary" : "default"}
              disabled={enrollment.isPending}
              onClick={() =>
                enrollment.mutate({
                  path: { id: a.id },
                  body: { enrolled: !a.enrolled },
                })
              }
            >
              {a.enrolled ? t("auditions.unenroll") : t("auditions.enroll")}
            </Button>
            {enrollment.isError ? (
              <p role="alert" className="mt-2 text-sm text-destructive">
                {errorMessage(enrollment.error)}
              </p>
            ) : null}
          </div>
        ) : null}
      </header>

      {data.links.length > 0 ? (
        <section className="mb-8">
          <h2 className="mb-3 font-display text-xl font-semibold">
            {t("detail.resources")}
          </h2>
          <div className="space-y-3">
            {data.links.map((link) => (
              <Card key={link.id} className="px-4 py-3">
                <p className="font-medium break-words">
                  <a
                    href={link.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1.5 hover:text-primary hover:underline hover:underline-offset-4"
                  >
                    {link.label}
                    <ExternalLink aria-hidden="true" className="h-3.5 w-3.5" />
                  </a>
                </p>
                <p className="mt-0.5 text-sm break-all text-muted-foreground">
                  {urlTail(link.url)}
                </p>
              </Card>
            ))}
          </div>
        </section>
      ) : null}

      {data.prepMap.length > 0 ? (
        <section className="mb-8">
          <div className="mb-3 flex items-baseline gap-2">
            <h2 className="font-display text-xl font-semibold">
              {t("prepmap.title")}
            </h2>
            <span className="text-sm text-muted-foreground">
              {tn("prepmap.meta", data.prepMap.length)}
            </span>
          </div>
          <PrepMap tiles={data.prepMap} />
          <PrepMap tiles={data.prepMapMobile} mobile />
          <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <span className="inline-flex gap-1" aria-hidden="true">
              {[0, 1, 2, 3, 4].map((level) => (
                <span
                  key={level}
                  className="block h-3.5 w-3.5 rounded"
                  style={{ backgroundColor: prepColor(level) }}
                />
              ))}
            </span>
            <span>{t("prepmap.legend")}</span>
          </div>
        </section>
      ) : null}

      <section className="mb-8">
        <div className="mb-3 flex items-baseline gap-2">
          <h2 className="font-display text-xl font-semibold">
            {t("detail.linked_title")}
          </h2>
          <span className="text-sm text-muted-foreground tabular-nums">
            {data.pieceCount}
          </span>
        </div>
        {data.pieces.length === 0 ? (
          <Empty>{t("detail.no_pieces")}</Empty>
        ) : rounds.length === 0 ? (
          <Card className="overflow-hidden">
            <ul className="divide-y">{data.pieces.map(renderPiece)}</ul>
          </Card>
        ) : (
          <div className="space-y-6">
            {rounds.map((round) => (
              <div key={round}>
                <h3 className="mb-2 text-sm font-semibold tracking-wide text-muted-foreground uppercase">
                  {round}
                </h3>
                <Card className="overflow-hidden">
                  <ul className="divide-y">
                    {data.pieces
                      .filter((p) => inRound(p, round))
                      .map(renderPiece)}
                  </ul>
                </Card>
              </div>
            ))}
            {unrounded.length > 0 ? (
              <Card className="overflow-hidden">
                <ul className="divide-y">{unrounded.map(renderPiece)}</ul>
              </Card>
            ) : null}
          </div>
        )}
      </section>

      <section className="mb-8">
        <div className="mb-3 flex items-baseline gap-2">
          <h2 className="font-display text-xl font-semibold">
            {t("mock.history")}
          </h2>
          <span className="text-sm text-muted-foreground tabular-nums">
            {data.mocks.length}
          </span>
        </div>
        <div className="mb-3 flex flex-wrap gap-2">
          <Button asChild>
            <Link to={`/auditions/${a.id}/mock`}>{t("mock.start")}</Link>
          </Button>
          <Button asChild variant="secondary">
            <Link to={`/auditions/${a.id}/readiness`}>{t("ready.title")}</Link>
          </Button>
        </div>
        {data.mocks.length === 0 ? (
          <Empty>{t("mock.empty")}</Empty>
        ) : (
          <div className="space-y-3">
            {data.mocks.map((mock) => (
              <Card key={mock.id} className="px-4 py-3">
                <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                  <p className="font-medium">
                    <Link
                      to={`/auditions/${a.id}/mock/${mock.id}`}
                      className="hover:text-primary hover:underline hover:underline-offset-4"
                    >
                      {fmtDate(mock.date)}
                    </Link>
                  </p>
                  <p className="text-sm text-muted-foreground">
                    {mock.roundName ? <>{mock.roundName} · </> : null}
                    {t(
                      "mock.progress",
                      mock.rated,
                      mock.items.length - mock.skipped,
                    )}
                    {mock.skipped > 0 ? (
                      <> · {t("mock.skipped_count", mock.skipped)}</>
                    ) : null}
                    {mock.rated > 0 ? (
                      <> · {t("mock.mean", fmtNum(mock.mean))}</>
                    ) : null}
                  </p>
                </div>
              </Card>
            ))}
          </div>
        )}
      </section>

      <p>
        <Link
          to="/auditions"
          className="inline-flex items-center gap-1.5 text-sm font-medium text-primary hover:underline hover:underline-offset-4"
        >
          <ArrowLeft aria-hidden="true" className="h-4 w-4" />
          {t("detail.back")}
        </Link>
      </p>
    </div>
  );
}
