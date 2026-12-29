import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "react-router";

import {
  deleteSessionHandlerMutation,
  getDiaryDayOptions,
  getDiaryDayQueryKey,
} from "@/client/@tanstack/react-query.gen";
import type { Session } from "@/client/types.gen";
import { PieceCard } from "@/components/cards";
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
import { fmtDate, fmtNum, t, tn } from "@/lib/i18n";
import { dur } from "./Diary";

function sessionLine(session: Session, segmentLabel?: string): React.ReactNode {
  const segment = segmentLabel ? ` · ${segmentLabel}` : "";
  if (session.note === "skipped") {
    return (
      <>
        <Badge variant="muted">{t("today.skipped_badge")}</Badge>
        {segment}
      </>
    );
  }
  if (session.note === "auto-skipped") {
    return (
      <>
        <Badge variant="muted">{t("today.skipped_plan_badge")}</Badge>
        {segment}
      </>
    );
  }
  if (session.note === "postponed") {
    return (
      <>
        <Badge variant="secondary">{t("day.badge_postponed")}</Badge>
        {segment}
      </>
    );
  }
  if (session.note === "baseline") {
    return (
      <>
        <Badge variant="secondary">{t("day.badge_baseline")}</Badge>
        {session.confidence > 0
          ? ` · ${t("session.security", session.confidence)}`
          : ""}
        {segment}
      </>
    );
  }
  const parts: string[] = [];
  if (session.minutes > 0) parts.push(dur(session.minutes));
  if (session.confidence > 0) {
    parts.push(t("session.security", session.confidence));
  }
  if (session.bpm != null) parts.push(t("session.metronome", session.bpm));
  if (session.note) parts.push(session.note);
  if (segmentLabel) parts.push(segmentLabel);
  return parts.join(" · ");
}

function DeleteSessionButton({
  pending,
  onDelete,
}: {
  pending: boolean;
  onDelete: () => void;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className="ml-auto min-h-9 shrink-0"
      disabled={pending}
      onClick={() => {
        if (window.confirm(t("session.delete"))) {
          onDelete();
        }
      }}
    >
      {t("session.delete")}
    </Button>
  );
}

export default function DiaryDay() {
  useLang();
  const { date = "" } = useParams();
  const queryClient = useQueryClient();
  const query = useQuery(getDiaryDayOptions({ path: { date } }));
  const remove = useMutation(deleteSessionHandlerMutation());
  // One entry can rest on several session rows (a skipped card
  // with more than one marker): remove them in order, stop at
  // the first failure, and always refetch the day so the view
  // and its totals match what the server kept.
  const removeSessions = async (ids: number[]) => {
    try {
      for (const id of ids) {
        await remove.mutateAsync({ path: { id } });
      }
    } catch {
      // The mutation error renders below; the entry stays.
    } finally {
      await queryClient.invalidateQueries({
        queryKey: getDiaryDayQueryKey({ path: { date } }),
      });
    }
  };

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;

  return (
    <div className="mx-auto w-full max-w-3xl space-y-5">
      <PageHead
        overline="nav.diary"
        title={fmtDate(data.date)}
        subtitle={`${dur(data.minutes)} ${t("day.logged")} · ${tn("pieces.count", data.practiced)}`}
      />

      {remove.error ? (
        <div
          role="alert"
          className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
        >
          {errorMessage(remove.error)}
        </div>
      ) : null}

      {data.mocks.length > 0 ? (
        <Card className="overflow-hidden">
          <ul className="divide-y">
            {data.mocks.map((mock) => (
              <li key={mock.mockId}>
                <Link
                  to={`/auditions/${mock.auditionId}/mock/${mock.mockId}`}
                  className="block px-4 py-3 transition hover:bg-secondary/50"
                >
                  <div className="space-y-1">
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <strong className="min-w-0 break-words">
                        {t("mock.title")} · {mock.auditionName}
                      </strong>
                      <Badge>{t("mock.mean", fmtNum(mock.mean))}/5</Badge>
                    </div>
                    <p className="text-sm text-muted-foreground">
                      {t("mock.progress", mock.rated, mock.total)}
                      {mock.skipped > 0
                        ? ` · ${t("mock.skipped_count", mock.skipped)}`
                        : ""}
                      {mock.roundName ? ` · ${mock.roundName}` : ""}
                    </p>
                  </div>
                </Link>
              </li>
            ))}
          </ul>
        </Card>
      ) : null}

      {data.entries.length > 0 ? (
        <Card className="overflow-hidden">
          <ul className="divide-y">
            {data.entries.map((entry) => {
              const segmentById = new Map(
                entry.segmentLabels.map((segment) => [
                  segment.id,
                  segment.label,
                ]),
              );
              return (
                <PieceCard
                  frame="row"
                  key={entry.pieceId}
                  title={entry.title}
                  titleHref={`/diary/piece/${entry.pieceId}`}
                  prep={entry.prep}
                  level={entry.level}
                  kind={null}
                  movement={entry.movement}
                  actions={
                    <div className="flex flex-wrap items-center gap-2">
                      <Link
                        className="text-sm text-muted-foreground underline-offset-4 hover:underline"
                        to={`/diary/piece/${entry.pieceId}?date=${data.date}#recorder`}
                      >
                        {t("rec.record")}
                      </Link>
                      {entry.minutes > 0 ? (
                        <Badge variant="secondary">{dur(entry.minutes)}</Badge>
                      ) : null}
                    </div>
                  }
                >
                  <div className="space-y-2">
                    {entry.sessions.map((session) => (
                      <p
                        key={session.id}
                        className="flex flex-wrap items-center gap-1 text-sm text-muted-foreground"
                      >
                        {sessionLine(
                          session,
                          session.segmentId != null
                            ? segmentById.get(session.segmentId)
                            : undefined,
                        )}
                        <DeleteSessionButton
                          pending={remove.isPending}
                          onDelete={() => void removeSessions([session.id])}
                        />
                      </p>
                    ))}
                  </div>
                </PieceCard>
              );
            })}
          </ul>
        </Card>
      ) : null}
      {data.entries.length === 0 &&
      data.skipped.length === 0 &&
      data.mocks.length === 0 ? (
        <Empty>{t("day.no_sessions")}</Empty>
      ) : null}

      {data.skipped.length > 0 ? (
        <section className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-display text-2xl font-semibold">
              {t("day.skipped_title")}
            </h2>
            <span className="text-sm text-muted-foreground">
              {tn("day.skipped_meta", data.skipped.length)}
            </span>
          </div>
          <Card className="overflow-hidden">
            <ul className="divide-y">
              {data.skipped.map((entry) => (
                <PieceCard
                  frame="row"
                  key={entry.piece.id}
                  piece={entry.piece}
                  className="opacity-80"
                  titleBadges={
                    <Badge variant="muted">
                      {entry.auto
                        ? t("today.skipped_plan_badge")
                        : t("today.skipped_badge")}
                    </Badge>
                  }
                >
                  {entry.sessionIds.length > 0 ? (
                    <div className="flex">
                      <DeleteSessionButton
                        pending={remove.isPending}
                        onDelete={() => void removeSessions(entry.sessionIds)}
                      />
                    </div>
                  ) : null}
                </PieceCard>
              ))}
            </ul>
          </Card>
        </section>
      ) : null}

      <Button asChild variant="secondary" className="min-h-11">
        <Link to="/diary">← {t("day.back")}</Link>
      </Button>
    </div>
  );
}
