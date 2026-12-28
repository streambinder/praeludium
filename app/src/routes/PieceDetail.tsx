import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useParams, useSearchParams } from "react-router";

import {
  deleteRecordingHandlerMutation,
  deleteRecordingShareMutation,
  getPieceOptions,
  getPieceQueryKey,
  postRecordingShareMutation,
} from "@/client/@tanstack/react-query.gen";
import { LineChart, Sparkline } from "@/components/charts";
import { Recorder } from "@/components/recorder";
import {
  Empty,
  errorMessage,
  PageHead,
  QueryState,
  useLang,
} from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { fmtDate, fmtNum, t, tn } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { dur, prepColor } from "./Diary";

function PrepDot({ level, prep }: { level: number; prep: number }) {
  return (
    <span
      role="img"
      title={t("prep.label", Math.round(prep * 100))}
      aria-label={t("prep.label", Math.round(prep * 100))}
      className="inline-block h-3 w-3 shrink-0 rounded-full ring-1 ring-black/20"
      style={{ backgroundColor: prepColor(level) }}
    />
  );
}

function durationLabel(seconds: number): string {
  const mins = Math.floor(seconds / 60);
  const secs = seconds % 60;
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

function confLabel(conf: number, rated: boolean): string {
  if (!rated) return t("conf.unrated");
  if (conf < 1) return t("conf.untouched");
  return `${Math.round(conf)}/5`;
}

function sinceLabel(since: number, never: boolean): string {
  if (never) return t("since.never");
  if (since === 0) return t("since.today");
  if (since === 1) return t("since.yesterday");
  return t("since.days_ago", since);
}

export default function PieceDetail() {
  useLang();
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const [params] = useSearchParams();
  const date = params.get("date") ?? undefined;
  const queryClient = useQueryClient();
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const options = getPieceOptions({ path: { id }, query: { date } });
  const query = useQuery(options);
  const invalidate = () => {
    void queryClient.invalidateQueries({
      queryKey: getPieceQueryKey({ path: { id }, query: { date } }),
    });
  };
  const share = useMutation({
    ...postRecordingShareMutation(),
    onSuccess: invalidate,
  });
  const revoke = useMutation({
    ...deleteRecordingShareMutation(),
    onSuccess: invalidate,
  });
  const remove = useMutation({
    ...deleteRecordingHandlerMutation(),
    onSuccess: invalidate,
  });

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;
  const { piece, score } = data;
  const item = score.item;
  const segmentBySession = new Map(
    data.sessionSegments.map((segment) => [segment.sessionId, segment.label]),
  );
  const mutationError = share.error ?? revoke.error ?? remove.error;
  const nearest = item.upcoming[0];

  return (
    <div className="mx-auto w-full max-w-3xl space-y-5">
      <div>
        <PageHead
          overline="piece.overline"
          title={`${piece.composer} — ${piece.work}`}
          subtitle={piece.movement || undefined}
        />
        <div className="-mt-3 mb-2 flex items-center gap-2 text-sm text-muted-foreground">
          <PrepDot level={piece.level} prep={piece.prep} />
          <span>{t("prep.label", Math.round(piece.prep * 100))}</span>
        </div>
        {piece.auditions.length > 0 ? (
          <div className="space-y-2">
            {piece.auditions.map((audition) => (
              <div
                key={`${audition.id}-${audition.roundId ?? 0}`}
                className="flex flex-wrap items-center gap-2"
              >
                <Badge
                  variant="outline"
                  className={cn("gap-1.5", audition.past && "opacity-60")}
                >
                  <span className="max-w-56 truncate">{audition.name}</span>
                  {audition.roundName ? (
                    <span>· {audition.roundName}</span>
                  ) : null}
                  <PrepDot level={audition.level} prep={audition.prep} />
                </Badge>
                {audition.optional ? (
                  <Badge variant="secondary">{t("link.optional")}</Badge>
                ) : null}
                {audition.note ? (
                  <span className="text-sm text-muted-foreground">
                    {t("field.note")}: {audition.note}
                  </span>
                ) : null}
                {audition.segmentLabels.length > 0 ? (
                  <span className="text-sm text-muted-foreground">
                    {t("segment.parts")}: {audition.segmentLabels.join(", ")}
                  </span>
                ) : null}
              </div>
            ))}
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">
            {t("piece.none_linked")}
          </p>
        )}
      </div>

      {mutationError ? (
        <div
          role="alert"
          className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
        >
          {errorMessage(mutationError)}
        </div>
      ) : null}

      {data.confidencePoints.length > 0 ? (
        <Card>
          <CardHeader>
            <CardTitle>{t("piece.security_history")}</CardTitle>
          </CardHeader>
          <CardContent>
            <Sparkline
              ariaLabel={t("piece.spark_aria")}
              formatValue={(v) => fmtNum(v, 0)}
              data={data.confidencePoints.map((point) => ({
                label: fmtDate(point.date),
                value: point.confidence,
                tooltip: t(
                  "piece.spark_point",
                  fmtDate(point.date),
                  point.confidence,
                ),
              }))}
            />
          </CardContent>
        </Card>
      ) : null}

      {data.tempoPoints.length > 0 ? (
        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <CardTitle>{t("piece.tempo_title")}</CardTitle>
              <span className="text-sm text-muted-foreground">
                {t("piece.tempo_latest", data.tempoLatest)}
                {piece.targetBpm != null
                  ? ` · ${t("piece.tempo_target", piece.targetBpm)}`
                  : ""}
              </span>
            </div>
          </CardHeader>
          <CardContent>
            <LineChart
              ariaLabel={t("piece.tempo_title")}
              formatValue={(v) => fmtNum(v, 0)}
              targetValue={piece.targetBpm ?? undefined}
              series={[
                {
                  points: data.tempoPoints.map((point) => ({
                    label: fmtDate(point.date),
                    value: point.bpm,
                    tooltip: `${fmtDate(point.date)} · ${t("session.metronome", point.bpm)}`,
                  })),
                },
              ]}
            />
          </CardContent>
        </Card>
      ) : null}

      <Card id="recorder">
        <CardHeader>
          <div className="flex items-center justify-between gap-3">
            <CardTitle>{t("rec.title")}</CardTitle>
            <span className="text-sm text-muted-foreground">
              {data.recordings.length}
            </span>
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          <Recorder
            pieceId={piece.id}
            takenOn={data.recorderDate}
            onUploaded={invalidate}
          />
          {data.recordings.length === 0 ? (
            <Empty>{t("rec.empty")}</Empty>
          ) : (
            data.recordings.map((recording) => (
              <article
                key={recording.id}
                className="space-y-3 rounded-lg border p-4"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <strong>{fmtDate(recording.takenOn)}</strong>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {durationLabel(recording.durationSec)}
                  </span>
                  {recording.mockItemId != null ? (
                    <Badge variant="secondary">{t("rec.mock")}</Badge>
                  ) : null}
                  <span className="ml-auto flex flex-wrap gap-1.5">
                    {recording.shareToken ? (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        className="min-h-9"
                        onClick={() => {
                          const url = `${window.location.origin}/share/${recording.shareToken}`;
                          void navigator.clipboard?.writeText(url).then(() => {
                            setCopiedId(recording.id);
                            window.setTimeout(() => setCopiedId(null), 1500);
                          });
                        }}
                      >
                        {copiedId === recording.id ? "✓" : t("rec.copy_link")}
                      </Button>
                    ) : null}
                    {recording.shareToken ? (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        className="min-h-9"
                        disabled={revoke.isPending}
                        onClick={() =>
                          revoke.mutate({ path: { id: recording.id } })
                        }
                      >
                        {t("rec.revoke")}
                      </Button>
                    ) : (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        className="min-h-9"
                        disabled={share.isPending}
                        onClick={() =>
                          share.mutate({ path: { id: recording.id } })
                        }
                      >
                        {t("rec.share")}
                      </Button>
                    )}
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="min-h-9"
                      disabled={remove.isPending}
                      onClick={() => {
                        if (window.confirm(t("rec.delete"))) {
                          remove.mutate({ path: { id: recording.id } });
                        }
                      }}
                    >
                      {t("rec.delete")}
                    </Button>
                  </span>
                </div>
                {recording.shareToken ? (
                  <p className="text-sm break-all text-muted-foreground">
                    {t("rec.share_note")}{" "}
                    <code>/share/{recording.shareToken}</code>
                  </p>
                ) : null}
                {/* biome-ignore lint/a11y/useMediaCaption: a user take has no caption track */}
                <audio
                  controls
                  preload="none"
                  src={`/api/recordings/${recording.id}/audio`}
                  className="w-full max-w-full"
                />
              </article>
            ))
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <CardTitle>{t("piece.today_score")}</CardTitle>
            {score.hasUpcoming ? (
              <span className="font-display text-xl font-semibold tabular-nums">
                {fmtNum(item.score)}
              </span>
            ) : null}
          </div>
        </CardHeader>
        <CardContent className="space-y-3 text-sm">
          {!score.hasUpcoming || !nearest ? (
            <p className="text-muted-foreground">{t("piece.no_upcoming")}</p>
          ) : (
            <>
              <ul className="list-disc space-y-1.5 pl-5">
                <li>
                  <strong>
                    {t("score.base_name")} {fmtNum(item.base)}
                  </strong>{" "}
                  — {tn("score.auditions_count", item.upcoming.length)}{" "}
                  {item.upcoming
                    .map(
                      (audition) =>
                        `${audition.name} (${t("score.priority", audition.weight)})`,
                    )
                    .join(", ")}
                </li>
                <li>
                  <strong>
                    {t("score.urgency_name")} {fmtNum(item.urgency)}
                  </strong>{" "}
                  — {t("score.urgency_why", item.days, nearest.name)}
                </li>
                <li>
                  <strong>
                    {t("score.need_name")} {fmtNum(item.need)}
                  </strong>{" "}
                  — {t("score.need_why", confLabel(item.conf, item.confRated))}
                </li>
                <li>
                  <strong>
                    {t("score.recency_name")} {fmtNum(item.recency)}
                  </strong>{" "}
                  — {sinceLabel(item.since, item.sinceNever)}
                </li>
                {item.diff > 1 ? (
                  <li>
                    <strong>
                      {t("score.difficulty_name")} ×{fmtNum(item.diff)}
                    </strong>{" "}
                    — {t("score.difficulty_why", piece.difficulty)}
                  </li>
                ) : null}
                {item.rest < 1 ? (
                  <li>
                    <strong>
                      {t("score.rest_name")} ×{fmtNum(item.rest)}
                    </strong>{" "}
                    — {t("score.rest_why")}
                  </li>
                ) : null}
              </ul>
              <p className="rounded-md bg-secondary p-3 break-words tabular-nums">
                {t("score.formula")}
                {fmtNum(item.base)} × {fmtNum(item.urgency)} ×{" "}
                {fmtNum(item.need)} × {fmtNum(item.recency)}
                {item.diff > 1 ? ` × ${fmtNum(item.diff)}` : ""}
                {item.rest < 1 ? ` × ${fmtNum(item.rest)}` : ""} ={" "}
                <strong>{fmtNum(item.score)}</strong>
              </p>
              {score.skipped ? (
                <p className="text-muted-foreground">
                  {t("piece.skipped_today")}
                </p>
              ) : score.rank > 0 ? (
                <p className="text-muted-foreground">
                  {t("piece.rank", score.rank, score.candidates)}{" "}
                  {score.inTop ? t("piece.rank_in") : t("piece.rank_out")}.
                </p>
              ) : null}
              {score.inTop ? (
                <p className="text-muted-foreground">{t("piece.already_in")}</p>
              ) : score.forecastDate ? (
                <p className="text-muted-foreground">
                  <strong>{t("piece.forecast_label")}:</strong>{" "}
                  {t("piece.forecast_in_a")}
                  <strong>{fmtDate(score.forecastDate)}</strong>
                  {t(
                    "piece.forecast_in_b",
                    fmtNum(score.forecastScore),
                    score.forecastWhy,
                  )}
                </p>
              ) : (
                <p className="text-muted-foreground">
                  <strong>{t("piece.forecast_label")}:</strong>{" "}
                  {t("piece.forecast_never_a")}
                  {nearest.name}, {fmtDate(nearest.date)}
                  {t("piece.forecast_never_b")}
                </p>
              )}
            </>
          )}
        </CardContent>
      </Card>

      <section className="space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="font-display text-2xl font-semibold">
            {t("piece.sessions")}
          </h2>
          <span className="text-sm text-muted-foreground">
            {data.sessions.length}
          </span>
        </div>
        {data.sessions.length === 0 ? (
          <Empty>{t("piece.no_sessions")}</Empty>
        ) : (
          data.sessions.map((session) => {
            const segment = segmentBySession.get(session.id);
            const special =
              session.note === "postponed" ||
              session.note === "skipped" ||
              session.note === "auto-skipped" ||
              session.note === "baseline";
            return (
              <Card key={session.id}>
                <CardContent className="space-y-2 pt-5">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <strong className="mr-1">{fmtDate(session.date)}</strong>
                    {session.minutes > 0 ? (
                      <Badge variant="secondary">{dur(session.minutes)}</Badge>
                    ) : null}
                    {session.confidence > 0 ? (
                      <Badge>{t("session.security", session.confidence)}</Badge>
                    ) : null}
                    {session.bpm != null ? (
                      <Badge variant="secondary">
                        {t("session.metronome", session.bpm)}
                      </Badge>
                    ) : null}
                    {segment ? (
                      <Badge variant="outline">{segment}</Badge>
                    ) : null}
                    {session.note === "postponed" ? (
                      <Badge variant="secondary">
                        {t("day.badge_postponed")}
                      </Badge>
                    ) : null}
                    {session.note === "skipped" ? (
                      <Badge variant="muted">{t("today.skipped_badge")}</Badge>
                    ) : null}
                    {session.note === "auto-skipped" ? (
                      <Badge variant="muted">
                        {t("today.skipped_plan_badge")}
                      </Badge>
                    ) : null}
                    {session.note === "baseline" ? (
                      <Badge variant="secondary">
                        {t("day.badge_baseline")}
                      </Badge>
                    ) : null}
                  </div>
                  {!special && session.note ? (
                    <p className="text-sm break-words text-muted-foreground">
                      {session.note}
                    </p>
                  ) : null}
                </CardContent>
              </Card>
            );
          })
        )}
      </section>

      <Button asChild variant="secondary" className="min-h-11">
        <Link to="/pieces">← {t("piece.back")}</Link>
      </Button>
    </div>
  );
}
