import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";

import {
  deleteMockHandlerMutation,
  getMockOptions,
  getMockQueryKey,
  postMockRateMutation,
  postMockSkipMutation,
} from "@/client/@tanstack/react-query.gen";
import type { MockItem, MockRun as MockRunData } from "@/client/types.gen";
import { AuditionCard, PieceCard } from "@/components/cards";
import { Recorder } from "@/components/recorder";
import {
  errorMessage,
  PageHead,
  QueryState,
  useLang,
} from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Label, Progress } from "@/components/ui/input";
import { fmtDate, fmtNum, t } from "@/lib/i18n";

/**
 * Meta lines of a mock item card: the segment labels,
 * then the rating note when the surface shows one. The
 * movement and the link note ride the identity line.
 */
function itemMeta(item: MockItem, note?: string): React.ReactNode {
  if (item.segmentLabels.length === 0 && !note) return undefined;
  return (
    <>
      {item.segmentLabels.length > 0 ? (
        <p>
          {t("segment.parts")}: {item.segmentLabels.join(", ")}
        </p>
      ) : null}
      {note ? <p>{note}</p> : null}
    </>
  );
}

function PositionMark({ position }: { position: number }) {
  return (
    <span className="pt-0.5 text-sm font-medium text-muted-foreground tabular-nums">
      {position}.
    </span>
  );
}

function RateForm({
  item,
  lastStep,
  pending,
  onRate,
}: {
  item: MockItem;
  lastStep: boolean;
  pending: boolean;
  onRate: (confidence: number, note: string) => void;
}) {
  const [confidence, setConfidence] = useState(3);
  const [note, setNote] = useState("");
  return (
    <form
      className="space-y-5"
      onSubmit={(event) => {
        event.preventDefault();
        onRate(confidence, note);
      }}
    >
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-3">
          <Label htmlFor={`mock-confidence-${item.id}`}>{t("mock.rate")}</Label>
          <output
            htmlFor={`mock-confidence-${item.id}`}
            className="font-display text-2xl font-semibold tabular-nums"
          >
            {confidence}
          </output>
        </div>
        <input
          id={`mock-confidence-${item.id}`}
          type="range"
          min={1}
          max={5}
          step={1}
          value={confidence}
          onChange={(event) => setConfidence(Number(event.target.value))}
          className="h-11 w-full accent-[var(--primary)]"
        />
        <div
          aria-hidden="true"
          className="flex justify-between text-xs text-muted-foreground tabular-nums"
        >
          <span>1</span>
          <span>2</span>
          <span>3</span>
          <span>4</span>
          <span>5</span>
        </div>
      </div>
      <div className="space-y-2">
        <Label htmlFor={`mock-note-${item.id}`}>{t("field.note")}</Label>
        <Input
          id={`mock-note-${item.id}`}
          type="text"
          value={note}
          onChange={(event) => setNote(event.target.value)}
        />
      </div>
      <Button
        type="submit"
        disabled={pending}
        className="min-h-11 w-full sm:w-auto"
      >
        {lastStep ? t("mock.finish") : t("mock.next")}
      </Button>
    </form>
  );
}

export default function MockRun() {
  useLang();
  const { id: idParam, mockId: mockIdParam } = useParams();
  const auditionId = Number(idParam);
  const mockId = Number(mockIdParam);
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const query = useQuery(getMockOptions({ path: { mockID: mockId } }));

  const store = (data: MockRunData) => {
    queryClient.setQueryData(
      getMockQueryKey({ path: { mockID: mockId } }),
      data,
    );
  };
  const rate = useMutation({ ...postMockRateMutation(), onSuccess: store });
  const skip = useMutation({ ...postMockSkipMutation(), onSuccess: store });
  const remove = useMutation({
    ...deleteMockHandlerMutation(),
    onSuccess: () => navigate(`/auditions/${auditionId}`),
  });

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;
  const { audition, mock, current, past } = data;
  const total = mock.items.length - mock.skipped;
  const progress = total > 0 ? (mock.rated / total) * 100 : 100;
  const mutationError = rate.error ?? skip.error ?? remove.error;
  const recordingsByItem = new Map(
    data.itemRecordings.map((group) => [group.mockItemId, group.recordings]),
  );
  const skipItem = (itemId: number) =>
    skip.mutate({ path: { mockID: mockId }, body: { itemId } });
  // The excerpt of this audition link, not of another one.
  const currentLink = data.piece?.auditions.find(
    (link) => link.id === audition.id,
  );

  return (
    <div className="mx-auto w-full max-w-3xl space-y-5">
      <PageHead
        title={t("mock.title")}
        subtitle={[
          fmtDate(mock.date),
          mock.roundName,
          t("mock.progress", mock.rated, total),
          mock.skipped > 0 ? t("mock.skipped_count", mock.skipped) : "",
        ]
          .filter(Boolean)
          .join(" · ")}
      />
      <AuditionCard audition={audition} />
      <Progress
        value={progress}
        aria-label={t("mock.progress", mock.rated, total)}
      />
      {mutationError ? (
        <div
          role="alert"
          className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
        >
          {errorMessage(mutationError)}
        </div>
      ) : null}

      {current ? (
        <>
          <PieceCard
            piece={data.piece ?? undefined}
            title={data.piece ? undefined : current.title}
            titleHref={
              data.piece ? undefined : `/diary/piece/${current.pieceId}`
            }
            kind={data.piece ? undefined : null}
            movement={current.movement}
            excerpt={currentLink?.excerpt ?? ""}
            note={current.linkNote}
            leading={<PositionMark position={current.position} />}
            titleBadges={
              current.optional ? (
                <Badge variant="secondary">{t("link.optional")}</Badge>
              ) : undefined
            }
            meta={itemMeta(current)}
          >
            {mock.recordTake ? (
              <Recorder
                key={current.id}
                pieceId={current.pieceId}
                takenOn={data.recorderDate}
                mockItemId={current.id}
                onUploaded={() => {
                  void queryClient.invalidateQueries({
                    queryKey: getMockQueryKey({
                      path: { mockID: mockId },
                    }),
                  });
                }}
              />
            ) : null}
            <RateForm
              key={current.id}
              item={current}
              lastStep={data.lastStep}
              pending={rate.isPending}
              onRate={(confidence, note) =>
                rate.mutate({
                  path: { mockID: mockId },
                  body: { itemId: current.id, confidence, note },
                })
              }
            />
            <Button
              type="button"
              variant="secondary"
              disabled={skip.isPending}
              onClick={() => skipItem(current.id)}
              className="min-h-11 w-full sm:w-auto"
            >
              {t("mock.skip")}
            </Button>
          </PieceCard>

          {past.length > 0 ? (
            <Card className="overflow-hidden">
              <CardHeader className="px-4 py-3">
                <div className="flex items-center justify-between gap-3">
                  <CardTitle>{t("mock.played")}</CardTitle>
                  <span className="text-sm text-muted-foreground">
                    {past.length}
                  </span>
                </div>
              </CardHeader>
              <ul className="divide-y border-t">
                {past.map((item) => (
                  <PieceCard
                    key={item.id}
                    frame="row"
                    title={item.title}
                    titleHref={`/diary/piece/${item.pieceId}`}
                    kind={null}
                    movement={item.movement}
                    excerpt=""
                    note=""
                    leading={<PositionMark position={item.position} />}
                    titleBadges={
                      item.optional ? (
                        <Badge variant="secondary">{t("link.optional")}</Badge>
                      ) : undefined
                    }
                    meta={item.note ? <p>{item.note}</p> : undefined}
                    actions={
                      <span className="flex items-center gap-2">
                        {item.skipped ? (
                          <Badge variant="muted">{t("mock.skipped")}</Badge>
                        ) : (
                          <>
                            <Badge>
                              {t("session.security", item.confidence)}
                            </Badge>
                            <Button
                              type="button"
                              variant="secondary"
                              size="sm"
                              disabled={skip.isPending}
                              onClick={() => skipItem(item.id)}
                            >
                              {t("mock.skip")}
                            </Button>
                          </>
                        )}
                      </span>
                    }
                  />
                ))}
              </ul>
            </Card>
          ) : null}
        </>
      ) : (
        <Card className="overflow-hidden">
          <CardHeader className="px-4 py-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <CardTitle>{t("mock.done")}</CardTitle>
              <span className="text-sm text-muted-foreground">
                {t("mock.mean", fmtNum(data.mean))}/5
              </span>
            </div>
          </CardHeader>
          <ul className="divide-y border-t">
            {mock.items.map((item) => {
              const recordings = recordingsByItem.get(item.id) ?? [];
              return (
                <PieceCard
                  key={item.id}
                  frame="row"
                  title={item.title}
                  titleHref={`/diary/piece/${item.pieceId}`}
                  kind={null}
                  movement={item.movement}
                  excerpt=""
                  note={item.linkNote}
                  leading={<PositionMark position={item.position} />}
                  meta={itemMeta(item, item.note)}
                  actions={
                    item.skipped ? (
                      <Badge variant="muted">{t("mock.skipped")}</Badge>
                    ) : (
                      <Badge>{t("session.security", item.confidence)}</Badge>
                    )
                  }
                >
                  {recordings.length > 0 || !item.skipped ? (
                    <>
                      {recordings.map((recording) => (
                        // biome-ignore lint/a11y/useMediaCaption: a user take has no caption track
                        <audio
                          key={recording.id}
                          controls
                          preload="none"
                          src={`/api/recordings/${recording.id}/audio`}
                          className="w-full max-w-full"
                        />
                      ))}
                      {!item.skipped ? (
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          disabled={skip.isPending}
                          onClick={() => skipItem(item.id)}
                        >
                          {t("mock.mark_skipped")}
                        </Button>
                      ) : null}
                    </>
                  ) : undefined}
                </PieceCard>
              );
            })}
          </ul>
        </Card>
      )}

      <div className="flex flex-wrap gap-2">
        <Button asChild variant="secondary" className="min-h-11">
          <Link to={`/auditions/${auditionId}`}>← {t("detail.back_to")}</Link>
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={remove.isPending}
          className="min-h-11"
          onClick={() => {
            if (window.confirm(t("mock.delete"))) {
              remove.mutate({ path: { mockID: mockId } });
            }
          }}
        >
          {t("mock.delete")}
        </Button>
      </div>
    </div>
  );
}
