import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Mic,
  Pause,
  Play,
  X,
} from "lucide-react";
import {
  type FormEvent,
  type ReactNode,
  type PointerEvent as ReactPointerEvent,
  useCallback,
  useEffect,
  useReducer,
  useRef,
  useState,
} from "react";
import { Link } from "react-router";

import {
  deleteAvailabilityHandlerMutation,
  getTodayOptions,
  getTodayQueryKey,
  postAvailabilityMutation,
  postSessionMutation,
  postSessionSkipMutation,
  putBaselineMutation,
} from "@/client/@tanstack/react-query.gen";
import type {
  Audition,
  Availability,
  Piece,
  PlanItem,
  Today as TodayData,
} from "@/client/types.gen";
import { Recorder } from "@/components/recorder";
import {
  errorMessage,
  QueryState,
  toastFailure,
  toastSuccess,
  useLang,
} from "@/components/shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input, Label, Progress, Select } from "@/components/ui/input";
import {
  fmtDate,
  fmtInt,
  fmtNum,
  getLang,
  type MessageKey,
  t,
  tn,
} from "@/lib/i18n";
import {
  clearTimer,
  elapsedMs,
  fmtClock,
  loadTimer,
  subscribeTimer,
  toggleTimer,
} from "@/lib/timer";
import { cn } from "@/lib/utils";

// ---------- formatting, mirroring the legacy render helpers ----------

function dur(mins: number): string {
  if (mins < 60) return `${mins}m`;
  return `${Math.floor(mins / 60)}:${String(mins % 60).padStart(2, "0")}h`;
}

function hhmm(mins: number): string {
  if (mins < 0) return "—";
  return `${String(Math.floor(mins / 60)).padStart(2, "0")}:${String(
    mins % 60,
  ).padStart(2, "0")}`;
}

function longDate(iso: string): string {
  const date = new Date(`${iso}T12:00:00`);
  if (Number.isNaN(date.getTime())) return iso;
  const text = new Intl.DateTimeFormat(getLang(), {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  }).format(date);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function kindLabel(kind: string): string {
  const key = `kind.${kind}` as MessageKey;
  const text = t(key);
  return text === key ? kind : text;
}

/** Round half to even, as the legacy f0/confidence labels did. */
function roundHalfEven(value: number): number {
  const floor = Math.floor(value);
  const rest = value - floor;
  if (rest > 0.5) return floor + 1;
  if (rest < 0.5) return floor;
  return floor % 2 === 0 ? floor : floor + 1;
}

function confLabel(conf: number, rated: boolean): string {
  if (!rated) return t("conf.unrated");
  if (conf < 1) return t("conf.untouched");
  return `${roundHalfEven(conf)}/5`;
}

function sinceLabel(since: number, never: boolean): string {
  if (never) return t("since.never");
  if (since === 0) return t("since.today");
  if (since === 1) return t("since.yesterday");
  return t("since.days_ago", since);
}

function titleOf(piece: Piece): string {
  return `${piece.composer} — ${piece.work}`;
}

function useInvalidateToday() {
  const queryClient = useQueryClient();
  return () =>
    void queryClient.invalidateQueries({ queryKey: getTodayQueryKey() });
}

// ---------- small shared pieces ----------

const LEVEL_COLORS = ["#ede9dc", "#dfe6cf", "#b7cda2", "#7ea26d", "#4c6b43"];

function PrepDot({ prep, level }: { prep: number; level: number }) {
  const label = t("prep.label", Math.round(prep * 100));
  return (
    <span
      role="img"
      aria-label={label}
      title={label}
      className="inline-block h-2.5 w-2.5 shrink-0 rounded-full shadow-[inset_0_0_0_1px_rgb(33_28_21/22%)]"
      style={{
        backgroundColor:
          LEVEL_COLORS[Math.max(0, Math.min(4, Math.round(level)))],
      }}
    />
  );
}

function AuditionChips({ auditions }: { auditions: Audition[] }) {
  if (auditions.length === 0) return null;
  return (
    <div className="flex flex-wrap gap-1.5">
      {auditions.map((audition) => (
        <Badge
          key={audition.id}
          variant="outline"
          className="max-w-full gap-1.5"
        >
          <span className="truncate">{audition.name}</span>
          <PrepDot prep={audition.prep} level={audition.level} />
        </Badge>
      ))}
    </div>
  );
}

function PieceLinks({ pieces }: { pieces: Piece[] }) {
  return (
    <>
      {pieces.map((piece, index) => (
        <span key={piece.id}>
          {index > 0 ? " · " : null}
          <Link
            to={`/diary/piece/${piece.id}`}
            className="hover:text-primary hover:underline"
          >
            {titleOf(piece)}
          </Link>
        </span>
      ))}
    </>
  );
}

function SectionHead({ title, meta }: { title: string; meta?: ReactNode }) {
  return (
    <div className="mb-3 flex flex-wrap items-baseline justify-between gap-2">
      <h2 className="font-display text-xl font-semibold tracking-tight">
        {title}
      </h2>
      {meta ? (
        <span className="text-sm text-muted-foreground">{meta}</span>
      ) : null}
    </div>
  );
}

function FormError({ error }: { error: unknown }) {
  if (!error) return null;
  return (
    <p role="alert" className="text-sm text-destructive">
      {errorMessage(error)}
    </p>
  );
}

function ConfidenceSlider({
  id,
  value,
  onChange,
  min = 1,
  output,
}: {
  id: string;
  value: number;
  onChange: (value: number) => void;
  min?: number;
  output: string;
}) {
  return (
    <div className="space-y-1.5">
      <Label htmlFor={id}>{t("field.security")}</Label>
      <div className="flex items-center gap-2">
        <input
          id={id}
          type="range"
          min={min}
          max={5}
          step={1}
          value={value}
          onChange={(event) => onChange(Number(event.target.value))}
          className="h-10 min-w-0 flex-1 accent-primary"
        />
        <output htmlFor={id} className="w-14 shrink-0 text-sm tabular-nums">
          {output}
        </output>
      </div>
    </div>
  );
}

// ---------- timer ----------

function TimerControl({
  day,
  pieceId,
  title,
  targetMin,
  large,
  onUse,
}: {
  day: string;
  pieceId: number;
  title: string;
  targetMin: number;
  large?: boolean;
  onUse: (minutes: number) => void;
}) {
  const [, force] = useReducer((n: number) => n + 1, 0);
  useEffect(() => subscribeTimer(force), []);
  useEffect(() => {
    const id = window.setInterval(force, 500);
    return () => window.clearInterval(id);
  }, []);
  const state = loadTimer(day, pieceId);
  const elapsed = elapsedMs(state);
  const running = state.since !== 0;
  return (
    <div className="flex flex-wrap items-center gap-3">
      <span
        className={cn(
          "font-display tabular-nums",
          large ? "text-5xl font-semibold" : "text-3xl",
          running && "text-primary",
        )}
      >
        {fmtClock(elapsed)}
        {targetMin > 0 ? (
          <span
            className={cn(
              "text-muted-foreground",
              large ? "text-2xl" : "text-lg",
            )}
          >
            {" "}
            / {targetMin}:00
          </span>
        ) : null}
      </span>
      <Button
        type="button"
        variant={running ? "secondary" : "default"}
        size={large ? "lg" : "default"}
        disabled={pieceId <= 0}
        onClick={() => toggleTimer({ day, pieceId, title, targetMin })}
      >
        {running ? <Pause /> : <Play />}
        {running
          ? t("timer.pause")
          : state.acc > 0
            ? t("timer.resume")
            : t("timer.start")}
      </Button>
      {elapsed >= 1000 ? (
        <Button
          type="button"
          variant="secondary"
          onClick={() => {
            onUse(Math.max(1, Math.round(elapsed / 60000)));
            clearTimer(day, pieceId);
          }}
        >
          {t("timer.use")}
        </Button>
      ) : null}
    </div>
  );
}

// ---------- plan card ----------

function WhyToday({ item }: { item: PlanItem }) {
  const factors: string[] = [
    fmtNum(item.base),
    fmtNum(item.urgency),
    fmtNum(item.need),
    fmtNum(item.recency),
  ];
  if (item.diff > 1) factors.push(fmtNum(item.diff));
  if (item.rest < 1) factors.push(fmtNum(item.rest));
  return (
    <details>
      <summary className="cursor-pointer text-sm font-medium text-primary">
        {t("today.why", fmtNum(item.score))}
      </summary>
      <div className="mt-2 space-y-1 text-sm text-muted-foreground">
        <ul className="list-disc space-y-1 pl-5">
          <li>
            <strong className="text-foreground">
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
          {item.upcoming[0] ? (
            <li>
              <strong className="text-foreground">
                {t("score.urgency_name")} {fmtNum(item.urgency)}
              </strong>{" "}
              — {t("score.urgency_why", item.days, item.upcoming[0].name)}
            </li>
          ) : null}
          <li>
            <strong className="text-foreground">
              {t("score.need_name")} {fmtNum(item.need)}
            </strong>{" "}
            — {t("score.need_why", confLabel(item.conf, item.confRated))}
          </li>
          <li>
            <strong className="text-foreground">
              {t("score.recency_name")} {fmtNum(item.recency)}
            </strong>{" "}
            — {sinceLabel(item.since, item.sinceNever)}
          </li>
          {item.diff > 1 ? (
            <li>
              <strong className="text-foreground">
                {t("score.difficulty_name")} ×{fmtNum(item.diff)}
              </strong>{" "}
              — {t("score.difficulty_why", item.piece.difficulty)}
            </li>
          ) : null}
          {item.rest < 1 ? (
            <li>
              <strong className="text-foreground">
                {t("score.rest_name")} ×{fmtNum(item.rest)}
              </strong>{" "}
              — {t("score.rest_why")}
            </li>
          ) : null}
        </ul>
        <p>
          {t("score.formula")}
          {factors.join(" × ")} ={" "}
          <strong className="text-foreground">{fmtNum(item.score)}</strong>
        </p>
      </div>
    </details>
  );
}

function PlanCard({
  item,
  day,
  rank,
  primary,
}: {
  item: PlanItem;
  day: string;
  rank: number;
  primary: boolean;
}) {
  const invalidate = useInvalidateToday();
  const pool = item.pool.length > 0 ? item.pool : null;
  const [pieceId, setPieceId] = useState(pool ? pool[0].id : item.piece.id);
  const [minutes, setMinutes] = useState(String(item.minutes));
  const minutesDirty = useRef(false);
  const [confidence, setConfidence] = useState(
    Math.max(1, Math.min(5, roundHalfEven(item.conf))),
  );
  const [bpm, setBpm] = useState("");
  const [segmentId, setSegmentId] = useState("");
  const [note, setNote] = useState("");
  const [skipArmed, setSkipArmed] = useState(false);
  const [recorderOpen, setRecorderOpen] = useState(false);
  const skipTimer = useRef<number | null>(null);

  // Suggested minutes reallocate after writes; follow them
  // until the user edits the field by hand.
  useEffect(() => {
    if (!minutesDirty.current) setMinutes(String(item.minutes));
  }, [item.minutes]);
  useEffect(
    () => () => {
      if (skipTimer.current !== null) window.clearTimeout(skipTimer.current);
    },
    [],
  );

  const log = useMutation({
    ...postSessionMutation(),
    onSuccess: () => {
      clearTimer(day, pieceId);
      toastSuccess("toast.session_logged");
      setPieceId(pool ? pool[0].id : item.piece.id);
      minutesDirty.current = false;
      setMinutes(String(item.minutes));
      setConfidence(Math.max(1, Math.min(5, roundHalfEven(item.conf))));
      setBpm("");
      setSegmentId("");
      setNote("");
      invalidate();
    },
    onError: toastFailure,
  });
  const skip = useMutation({
    ...postSessionSkipMutation(),
    onSuccess: () => {
      clearTimer(day, pieceId);
      invalidate();
    },
  });

  const selected = pool?.find((piece) => piece.id === pieceId) ?? item.piece;
  const busy = log.isPending || skip.isPending;

  function submit(event: FormEvent) {
    event.preventDefault();
    log.mutate({
      body: {
        pieceId,
        minutes: Number.parseInt(minutes, 10) || 0,
        confidence,
        date: day,
        note: note.trim() ? note : null,
        bpm: bpm ? Number.parseInt(bpm, 10) || null : null,
        segmentId: segmentId ? Number(segmentId) : null,
      },
    });
  }

  function tapSkip() {
    if (!skipArmed) {
      setSkipArmed(true);
      skipTimer.current = window.setTimeout(() => setSkipArmed(false), 3000);
      return;
    }
    if (skipTimer.current !== null) window.clearTimeout(skipTimer.current);
    setSkipArmed(false);
    skip.mutate({ body: { pieceId } });
  }

  return (
    <Card
      className={cn(
        "relative h-full space-y-3 p-4 sm:p-5",
        primary && "border-primary/60 shadow-md ring-1 ring-primary/30",
      )}
    >
      <span className="absolute top-4 right-4">
        <PrepDot prep={item.piece.prep} level={item.piece.level} />
      </span>
      <div className="flex items-start gap-3 pr-6">
        <span
          aria-hidden="true"
          className={cn(
            "flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-sm font-semibold",
            primary
              ? "bg-primary text-primary-foreground"
              : "bg-secondary text-secondary-foreground",
          )}
        >
          {rank}
        </span>
        <div className="min-w-0 space-y-1.5">
          <h3
            className={cn(
              "font-display font-semibold tracking-tight",
              primary ? "text-2xl" : "text-lg",
            )}
          >
            <PieceLinks pieces={pool ?? [item.piece]} />
          </h3>
          <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
            {pool ? (
              <Badge variant="secondary">{t("link.optional")}</Badge>
            ) : (
              <Badge variant="secondary">{kindLabel(item.piece.kind)}</Badge>
            )}
            {!pool && item.piece.movement ? (
              <span>{item.piece.movement}</span>
            ) : null}
            {item.logged > 0 ? (
              <Badge variant="done">
                <Check className="mr-1 h-3.5 w-3.5" />
                {dur(item.logged)}
              </Badge>
            ) : null}
          </div>
          {item.segments.length > 0 ? (
            <p className="text-sm text-muted-foreground">
              {t("segment.parts")}:{" "}
              {item.segments.map((segment) => segment.label).join(", ")}
            </p>
          ) : null}
          <AuditionChips auditions={item.upcoming} />
          <p className="text-sm font-medium text-primary">
            {t("today.suggested", dur(item.minutes))}
          </p>
        </div>
      </div>

      <WhyToday item={item} />

      <form onSubmit={submit} className="space-y-3">
        {pool ? (
          <div className="space-y-1.5">
            <Label htmlFor={`piece-${item.piece.id}`}>{t("today.piece")}</Label>
            <Select
              id={`piece-${item.piece.id}`}
              required
              value={pieceId}
              onChange={(event) => setPieceId(Number(event.target.value))}
            >
              {pool.map((piece) => (
                <option key={piece.id} value={piece.id}>
                  {titleOf(piece)}
                  {piece.movement ? ` (${piece.movement})` : ""}
                </option>
              ))}
            </Select>
          </div>
        ) : null}

        <TimerControl
          day={day}
          pieceId={pieceId}
          title={titleOf(selected)}
          targetMin={item.minutes}
          large={primary}
          onUse={(value) => {
            minutesDirty.current = true;
            setMinutes(String(value));
          }}
        />

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <Label htmlFor={`minutes-${item.piece.id}`}>
              {t("today.minutes")}
            </Label>
            <Input
              id={`minutes-${item.piece.id}`}
              type="number"
              inputMode="numeric"
              min={0}
              max={600}
              value={minutes}
              onChange={(event) => {
                minutesDirty.current = true;
                setMinutes(event.target.value);
              }}
            />
          </div>
          <ConfidenceSlider
            id={`confidence-${item.piece.id}`}
            value={confidence}
            onChange={setConfidence}
            output={`${confidence}/5`}
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <Label htmlFor={`bpm-${item.piece.id}`}>
              {t("field.metronome")}
            </Label>
            <Input
              id={`bpm-${item.piece.id}`}
              type="number"
              inputMode="numeric"
              min={1}
              max={400}
              placeholder={t("field.optional")}
              value={bpm}
              onChange={(event) => setBpm(event.target.value)}
            />
          </div>
          {item.segments.length > 0 && !pool ? (
            <div className="space-y-1.5">
              <Label htmlFor={`segment-${item.piece.id}`}>
                {t("segment.field")}
              </Label>
              <Select
                id={`segment-${item.piece.id}`}
                value={segmentId}
                onChange={(event) => setSegmentId(event.target.value)}
              >
                <option value="">{t("segment.whole")}</option>
                {item.segments.map((segment) => (
                  <option key={segment.id} value={segment.id}>
                    {segment.label}
                  </option>
                ))}
              </Select>
            </div>
          ) : null}
        </div>

        <div className="space-y-1.5">
          <Label htmlFor={`note-${item.piece.id}`}>{t("field.note")}</Label>
          <Input
            id={`note-${item.piece.id}`}
            type="text"
            placeholder={t("today.note_ph")}
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
        </div>

        <FormError error={log.error ?? skip.error} />
        <div className="flex flex-wrap gap-2">
          <Button
            type="submit"
            size={primary ? "lg" : "default"}
            disabled={busy}
          >
            {t("today.log")}
          </Button>
          <Button
            type="button"
            variant={skipArmed ? "default" : "secondary"}
            disabled={busy}
            onClick={tapSkip}
          >
            {skipArmed ? t("today.skip_confirm") : t("today.skip")}
          </Button>
        </div>
      </form>

      <details
        onToggle={(event) => setRecorderOpen(event.currentTarget.open)}
        className="border-t pt-3"
      >
        <summary className="flex cursor-pointer items-center gap-2 text-sm font-medium text-primary">
          <Mic className="h-4 w-4" />
          {t("rec.title")}
        </summary>
        {recorderOpen ? (
          <div className="pt-3">
            <Recorder pieceId={pieceId} takenOn={day} onUploaded={invalidate} />
          </div>
        ) : null}
      </details>
    </Card>
  );
}

// ---------- availability and manual log ----------

function AvailabilityForm({ day }: { day: string }) {
  const invalidate = useInvalidateToday();
  const [start, setStart] = useState("09:00");
  const [end, setEnd] = useState("12:00");
  const [label, setLabel] = useState("");
  const add = useMutation({
    ...postAvailabilityMutation(),
    onSuccess: () => {
      toastSuccess("toast.availability_added");
      setStart("09:00");
      setEnd("12:00");
      setLabel("");
      invalidate();
    },
    onError: toastFailure,
  });
  return (
    <form
      className="space-y-3"
      onSubmit={(event) => {
        event.preventDefault();
        add.mutate({
          body: { date: day, start, end, label: label.trim() ? label : null },
        });
      }}
    >
      <div className="grid grid-cols-2 gap-3">
        <div className="space-y-1.5">
          <Label htmlFor="avail-start">{t("avail.from")}</Label>
          <Input
            id="avail-start"
            type="time"
            required
            value={start}
            onChange={(event) => setStart(event.target.value)}
          />
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="avail-end">{t("avail.to")}</Label>
          <Input
            id="avail-end"
            type="time"
            required
            value={end}
            onChange={(event) => setEnd(event.target.value)}
          />
        </div>
      </div>
      <div className="space-y-1.5">
        <Label htmlFor="avail-label">{t("avail.label")}</Label>
        <Input
          id="avail-label"
          type="text"
          placeholder={t("avail.label_ph")}
          value={label}
          onChange={(event) => setLabel(event.target.value)}
        />
      </div>
      <FormError error={add.error} />
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={add.isPending}>
          {t("avail.add")}
        </Button>
        <Button
          type="button"
          variant="secondary"
          onClick={() => {
            setStart("09:00");
            setEnd("12:00");
          }}
        >
          {t("avail.preset3h")}
        </Button>
        <Button
          type="button"
          variant="secondary"
          onClick={() => {
            setStart("09:00");
            setEnd("18:00");
          }}
        >
          {t("avail.preset_day")}
        </Button>
      </div>
    </form>
  );
}

function WindowList({
  windows,
  busy,
  onDelete,
  deletingId,
}: {
  windows: Availability[];
  busy?: boolean;
  onDelete: (id: number) => void;
  deletingId: number | null;
}) {
  return (
    <>
      {windows.map((window) => (
        <li
          key={window.id}
          className="flex items-center gap-2 rounded-md bg-secondary/60 px-3 py-2 text-sm"
        >
          <span className="min-w-0 flex-1 truncate tabular-nums">
            {hhmm(window.startMin)}–{hhmm(window.endMin)}
            {window.label ? ` · ${window.label}` : ""}
            {busy ? (
              <em className="text-muted-foreground"> {t("today.busy")}</em>
            ) : null}
          </span>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            className="h-7 w-7 shrink-0"
            aria-label={t("common.delete_window")}
            disabled={deletingId === window.id}
            onClick={() => onDelete(window.id)}
          >
            <X className="h-4 w-4" />
          </Button>
        </li>
      ))}
    </>
  );
}

function ManualLog({ data }: { data: TodayData }) {
  const invalidate = useInvalidateToday();
  const [pieceId, setPieceId] = useState(0);
  const [minutes, setMinutes] = useState("10");
  const [date, setDate] = useState(data.date);
  const [confidence, setConfidence] = useState(3);
  const [bpm, setBpm] = useState("");
  const [segmentId, setSegmentId] = useState("");
  const segments =
    data.segments.find((entry) => entry.pieceId === pieceId)?.segments ?? [];
  const selected = data.pieces.find((piece) => piece.id === pieceId);
  const log = useMutation({
    ...postSessionMutation(),
    onSuccess: () => {
      if (pieceId > 0) clearTimer(data.date, pieceId);
      toastSuccess("toast.session_logged");
      setPieceId(0);
      setMinutes("10");
      setDate(data.date);
      setConfidence(3);
      setBpm("");
      setSegmentId("");
      invalidate();
    },
    onError: toastFailure,
  });
  return (
    <details>
      <summary className="cursor-pointer text-sm font-medium text-primary">
        {t("today.manual")}
      </summary>
      <form
        className="space-y-3 pt-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (pieceId <= 0) return;
          log.mutate({
            body: {
              pieceId,
              minutes: Number.parseInt(minutes, 10) || 0,
              confidence,
              date,
              bpm: bpm ? Number.parseInt(bpm, 10) || null : null,
              segmentId: segmentId ? Number(segmentId) : null,
            },
          });
        }}
      >
        <TimerControl
          day={data.date}
          pieceId={pieceId}
          title={selected ? titleOf(selected) : ""}
          targetMin={0}
          onUse={(value) => setMinutes(String(value))}
        />
        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <Label htmlFor="manual-piece">{t("today.piece")}</Label>
            <Select
              id="manual-piece"
              required
              value={pieceId || ""}
              onChange={(event) => {
                setPieceId(Number(event.target.value));
                setSegmentId("");
              }}
            >
              <option value="">{t("today.choose")}</option>
              {data.pieces.map((piece) => (
                <option key={piece.id} value={piece.id}>
                  {titleOf(piece)}
                  {piece.movement ? ` (${piece.movement})` : ""}
                </option>
              ))}
            </Select>
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="manual-minutes">{t("today.minutes")}</Label>
            <Input
              id="manual-minutes"
              type="number"
              inputMode="numeric"
              min={0}
              max={600}
              value={minutes}
              onChange={(event) => setMinutes(event.target.value)}
            />
          </div>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="manual-date">{t("field.session_date")}</Label>
          <Input
            id="manual-date"
            type="date"
            value={date}
            onChange={(event) => setDate(event.target.value)}
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <ConfidenceSlider
            id="manual-confidence"
            value={confidence}
            onChange={setConfidence}
            output={`${confidence}/5`}
          />
          <div className="space-y-1.5">
            <Label htmlFor="manual-bpm">{t("field.metronome")}</Label>
            <Input
              id="manual-bpm"
              type="number"
              inputMode="numeric"
              min={1}
              max={400}
              placeholder={t("field.optional")}
              value={bpm}
              onChange={(event) => setBpm(event.target.value)}
            />
          </div>
        </div>
        {segments.length > 0 ? (
          <div className="space-y-1.5">
            <Label htmlFor="manual-segment">{t("segment.field")}</Label>
            <Select
              id="manual-segment"
              value={segmentId}
              onChange={(event) => setSegmentId(event.target.value)}
            >
              <option value="">{t("segment.whole")}</option>
              {segments.map((segment) => (
                <option key={segment.id} value={segment.id}>
                  {segment.label}
                </option>
              ))}
            </Select>
          </div>
        ) : null}
        <FormError error={log.error} />
        <Button type="submit" disabled={log.isPending || pieceId <= 0}>
          {t("today.log")}
        </Button>
      </form>
    </details>
  );
}

function AvailabilityCard({ data }: { data: TodayData }) {
  const invalidate = useInvalidateToday();
  const remove = useMutation({
    ...deleteAvailabilityHandlerMutation(),
    onSuccess: invalidate,
  });
  const deletingId = remove.isPending
    ? (remove.variables?.path.id ?? null)
    : null;
  if (!data.hasAvailability) {
    return (
      <Card className="space-y-4 p-4 sm:p-5">
        <details open>
          <summary className="cursor-pointer font-display text-lg font-semibold">
            {t("today.generate_plan")}
          </summary>
          <div className="pt-3">
            <AvailabilityForm day={data.date} />
          </div>
        </details>
        <ManualLog data={data} />
      </Card>
    );
  }
  return (
    <Card className="space-y-4 p-4 sm:p-5">
      <SectionHead title={t("today.availability")} />
      <ul className="space-y-1.5">
        <WindowList
          windows={data.free}
          onDelete={(id) => remove.mutate({ path: { id } })}
          deletingId={deletingId}
        />
        <WindowList
          windows={data.busy}
          busy
          onDelete={(id) => remove.mutate({ path: { id } })}
          deletingId={deletingId}
        />
      </ul>
      <FormError error={remove.error} />
      <details>
        <summary className="cursor-pointer text-sm font-medium text-primary">
          {t("today.add_window")}
        </summary>
        <div className="pt-3">
          <AvailabilityForm day={data.date} />
        </div>
      </details>
      <ManualLog data={data} />
    </Card>
  );
}

// ---------- baseline ----------

function BaselineCard({ piece }: { piece: Piece }) {
  const invalidate = useInvalidateToday();
  const [value, setValue] = useState(0);
  const [touched, setTouched] = useState(false);
  const save = useMutation({
    ...putBaselineMutation(),
    onSuccess: () => {
      toastSuccess("toast.baseline_saved");
      invalidate();
    },
    onError: toastFailure,
  });
  return (
    <Card className="space-y-3 p-4">
      <div className="space-y-1.5">
        <h3 className="font-display text-lg font-semibold tracking-tight">
          <PieceLinks pieces={[piece]} />
        </h3>
        <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
          <Badge variant="secondary">{kindLabel(piece.kind)}</Badge>
          {piece.movement ? <span>{piece.movement}</span> : null}
        </div>
        <AuditionChips auditions={piece.auditions} />
      </div>
      <form
        className="flex flex-wrap items-end gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          save.mutate({ path: { id: piece.id }, body: { confidence: value } });
        }}
      >
        <div className="min-w-48 flex-1">
          <ConfidenceSlider
            id={`baseline-${piece.id}`}
            value={value}
            min={0}
            onChange={(next) => {
              setValue(next);
              setTouched(true);
            }}
            output={
              !touched
                ? t("today.to_declare")
                : value === 0
                  ? t("js.never_touched")
                  : `${value}/5`
            }
          />
        </div>
        <Button type="submit" size="sm" disabled={!touched || save.isPending}>
          {t("common.save")}
        </Button>
      </form>
      <FormError error={save.error} />
    </Card>
  );
}

// ---------- readiness and strip ----------

function ReadinessSummary({ data }: { data: TodayData }) {
  if (data.readiness.length === 0) return null;
  return (
    <Card className="space-y-3 p-4 sm:p-5">
      <SectionHead title={t("readiness.title")} />
      <div className="space-y-3">
        {data.readiness.map((row) => (
          <Link
            key={row.id}
            to={`/auditions/${row.id}`}
            className="block space-y-1.5 rounded-md focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            <div className="flex flex-wrap items-baseline gap-x-2 text-sm">
              <span className="font-medium">{row.name}</span>
              <span className="text-muted-foreground">
                {fmtDate(row.date)} · {tn("days.in", row.days)} ·{" "}
                {tn("pieces.count", row.pieces)}
              </span>
              <span className="ml-auto font-display text-lg font-semibold tabular-nums">
                {fmtInt(row.pct)}%
              </span>
            </div>
            <Progress value={row.pct} />
          </Link>
        ))}
      </div>
      <p className="text-sm text-muted-foreground">{t("readiness.note")}</p>
    </Card>
  );
}

function StudyStrip({ ranked }: { ranked: PlanItem[] }) {
  const stripRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef({
    startX: 0,
    startScroll: 0,
    dragging: false,
    moved: false,
  });
  const [canPrev, setCanPrev] = useState(false);
  const [canNext, setCanNext] = useState(false);

  const sync = useCallback(() => {
    const strip = stripRef.current;
    if (!strip) return;
    setCanPrev(strip.scrollLeft > 4);
    setCanNext(strip.scrollWidth - strip.scrollLeft - strip.clientWidth > 4);
  }, []);
  // Resync after every render: the ranked list can change
  // length under the strip after a write invalidates today.
  useEffect(sync);
  useEffect(() => {
    window.addEventListener("resize", sync);
    return () => window.removeEventListener("resize", sync);
  }, [sync]);

  if (ranked.length === 0) return null;

  function step(dir: number) {
    const strip = stripRef.current;
    if (!strip) return;
    const reduce = window.matchMedia(
      "(prefers-reduced-motion: reduce)",
    ).matches;
    strip.scrollTo({
      left: strip.scrollLeft + dir * strip.clientWidth,
      behavior: reduce ? "auto" : "smooth",
    });
  }

  function onPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    const strip = stripRef.current;
    if (!strip) return;
    dragRef.current = {
      startX: event.clientX,
      startScroll: strip.scrollLeft,
      dragging: true,
      moved: false,
    };
  }
  function onPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    const strip = stripRef.current;
    if (!drag.dragging || !strip) return;
    const dx = event.clientX - drag.startX;
    if (Math.abs(dx) > 6) drag.moved = true;
    if (drag.moved) strip.scrollLeft = drag.startScroll - dx;
  }
  function endDrag() {
    dragRef.current.dragging = false;
  }

  return (
    <section>
      <SectionHead
        title={t("today.study_today")}
        meta={tn("today.plan_meta", ranked.length)}
      />
      <div className="relative">
        <div
          ref={stripRef}
          onScroll={sync}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          onPointerLeave={endDrag}
          onClickCapture={(event) => {
            if (dragRef.current.moved) {
              event.preventDefault();
              event.stopPropagation();
              dragRef.current.moved = false;
            }
          }}
          className="-mx-4 flex snap-x scroll-px-4 gap-3 overflow-x-auto px-4 pb-2 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          {ranked.map((item) => {
            const pool = item.pool.length > 0 ? item.pool : null;
            return (
              <Card
                key={item.piece.id}
                className="w-[85%] shrink-0 snap-start space-y-2 p-4 sm:w-72"
              >
                <h3 className="font-display text-base font-semibold tracking-tight">
                  {item.leader ? (
                    <PieceLinks pieces={[item.leader]} />
                  ) : (
                    <PieceLinks pieces={pool ?? [item.piece]} />
                  )}
                </h3>
                <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
                  {pool ? (
                    <>
                      <Badge variant="secondary">{t("link.optional")}</Badge>
                      {item.hidden > 0 ? (
                        <Badge variant="outline">
                          {t("prepmap.hidden", item.hidden)}
                        </Badge>
                      ) : null}
                      {item.leader?.movement ? (
                        <span>{item.leader.movement}</span>
                      ) : null}
                    </>
                  ) : (
                    <>
                      <Badge variant="secondary">
                        {kindLabel(item.piece.kind)}
                      </Badge>
                      {item.piece.movement ? (
                        <span>{item.piece.movement}</span>
                      ) : null}
                    </>
                  )}
                </div>
                {item.segments.length > 0 ? (
                  <p className="text-sm text-muted-foreground">
                    {t("segment.parts")}:{" "}
                    {item.segments.map((segment) => segment.label).join(", ")}
                  </p>
                ) : null}
                <AuditionChips auditions={item.upcoming} />
                <p className="text-sm text-muted-foreground">
                  {t("today.why", fmtNum(item.score))}
                </p>
              </Card>
            );
          })}
        </div>
        {canPrev ? (
          <Button
            type="button"
            variant="secondary"
            size="icon"
            aria-label={t("today.strip_prev")}
            onClick={() => step(-1)}
            className="absolute top-1/2 -left-2 hidden -translate-y-1/2 rounded-full shadow-md md:flex"
          >
            <ChevronLeft />
          </Button>
        ) : null}
        {canNext ? (
          <Button
            type="button"
            variant="secondary"
            size="icon"
            aria-label={t("today.strip_next")}
            onClick={() => step(1)}
            className="absolute top-1/2 -right-2 hidden -translate-y-1/2 rounded-full shadow-md md:flex"
          >
            <ChevronRight />
          </Button>
        ) : null}
      </div>
    </section>
  );
}

// ---------- done and skipped ----------

function DoneCard({
  pieces,
  badge,
  kind,
  auditions,
  segments,
}: {
  pieces: Piece[];
  badge: ReactNode;
  kind: string | null;
  auditions: Audition[];
  segments?: string[];
}) {
  return (
    <Card className="space-y-2 p-4">
      <div className="flex items-start justify-between gap-3">
        <h3 className="min-w-0 font-display text-base font-semibold tracking-tight">
          <PieceLinks pieces={pieces} />
        </h3>
        {badge}
      </div>
      <div className="flex flex-wrap items-center gap-1.5">
        {kind ? (
          <Badge variant="secondary">{kindLabel(kind)}</Badge>
        ) : (
          <Badge variant="secondary">{t("link.optional")}</Badge>
        )}
        <AuditionChips auditions={auditions} />
      </div>
      {segments && segments.length > 0 ? (
        <p className="text-sm text-muted-foreground">
          {t("segment.parts")}: {segments.join(", ")}
        </p>
      ) : null}
    </Card>
  );
}

function DoneSkipped({ data }: { data: TodayData }) {
  const practiced = data.items.filter((item) => item.practiced);
  if (data.doneCount === 0 && data.skipped.length === 0) return null;
  const meta = [
    tn("today.done_count", data.doneCount),
    ...(data.skipped.length > 0
      ? [tn("today.skipped_count", data.skipped.length)]
      : []),
  ].join(" · ");
  return (
    <section>
      <SectionHead title={t("today.done_skipped")} meta={meta} />
      <div className="grid gap-3 md:grid-cols-2">
        {practiced.map((item) => (
          <DoneCard
            key={`done-${item.piece.id}`}
            pieces={item.pool.length > 0 ? item.pool : [item.piece]}
            kind={item.pool.length > 0 ? null : item.piece.kind}
            auditions={item.upcoming}
            segments={item.segments.map((segment) => segment.label)}
            badge={
              <Badge variant="done" className="shrink-0 gap-1.5">
                <Check className="h-3.5 w-3.5" />
                {dur(item.logged)}
                <PrepDot prep={item.piece.prep} level={item.piece.level} />
              </Badge>
            }
          />
        ))}
        {data.extraDone.map((entry) => (
          <DoneCard
            key={`extra-${entry.piece.id}`}
            pieces={[entry.piece]}
            kind={entry.piece.kind}
            auditions={entry.piece.auditions}
            badge={
              <Badge variant="done" className="shrink-0 gap-1.5">
                <Check className="h-3.5 w-3.5" />
                {dur(entry.logged)}
                <PrepDot prep={entry.piece.prep} level={entry.piece.level} />
              </Badge>
            }
          />
        ))}
        {data.skipped.map((entry) => (
          <DoneCard
            key={`skipped-${entry.piece.id}`}
            pieces={[entry.piece]}
            kind={entry.piece.kind}
            auditions={entry.piece.auditions}
            badge={
              <Badge variant="muted" className="shrink-0 gap-1.5">
                {entry.auto
                  ? t("today.skipped_plan_badge")
                  : t("today.skipped_badge")}
                <PrepDot prep={entry.piece.prep} level={entry.piece.level} />
              </Badge>
            }
          />
        ))}
      </div>
    </section>
  );
}

// ---------- page ----------

export default function Today() {
  useLang();
  const query = useQuery(getTodayOptions());
  if (query.isPending || query.isError || !query.data) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;
  const openItems = data.items.filter((item) => !item.practiced);
  const hasBaseline = data.baseline.length > 0;

  return (
    <div className="space-y-8">
      <header className="space-y-3">
        <p className="text-xs font-semibold tracking-[0.18em] text-primary uppercase">
          {t("today.overline")}
        </p>
        <h1 className="font-display text-3xl font-semibold tracking-tight sm:text-4xl">
          {longDate(data.date)}
        </h1>
        {data.hasAvailability ? (
          <>
            <div className="grid grid-cols-3 gap-3">
              {[
                [dur(data.budget), t("today.of_budget")],
                [fmtInt(data.planTotal), t("today.in_plan")],
                [dur(data.logged), t("today.logged_today")],
              ].map(([value, label]) => (
                <div key={label}>
                  <div className="font-display text-2xl font-semibold tabular-nums sm:text-3xl">
                    {value}
                  </div>
                  <div className="text-sm text-muted-foreground">{label}</div>
                </div>
              ))}
            </div>
            <div
              title={t("today.bar_aria", dur(data.logged), dur(data.budget))}
            >
              <Progress value={data.budgetPct} />
            </div>
            <p className="text-sm text-muted-foreground">
              {t("today.bar_note", data.loggedPct)}
            </p>
          </>
        ) : (
          <p className="max-w-prose text-muted-foreground">
            {t("today.intro")}
          </p>
        )}
      </header>

      {!data.hasAvailability ? <AvailabilityCard data={data} /> : null}

      {hasBaseline ? (
        <section>
          <SectionHead
            title={t("today.baseline_title")}
            meta={`${t("today.x_of_y", data.baselineDone, data.baselineTotal)} ${t("today.pieces_declared")}`}
          />
          <div className="mb-3 space-y-2">
            <Progress
              value={
                data.baselineTotal > 0
                  ? (data.baselineDone / data.baselineTotal) * 100
                  : 0
              }
            />
            <p className="text-sm text-muted-foreground">
              {t("today.baseline_intro")}
            </p>
          </div>
          <div className="grid gap-3 md:grid-cols-2">
            {data.baseline.map((piece) => (
              <BaselineCard key={piece.id} piece={piece} />
            ))}
          </div>
        </section>
      ) : data.hasAvailability ? (
        data.noBudget ? (
          <Card className="p-5 text-muted-foreground">
            {t("today.no_budget")}
          </Card>
        ) : data.items.length === 0 ? (
          <Card className="p-5 text-muted-foreground">
            {t("today.empty_plan_pre")}
            <Link to="/pieces" className="text-primary hover:underline">
              {t("nav.pieces")}
            </Link>
            {t("today.empty_plan_post")}
          </Card>
        ) : openItems.length > 0 ? (
          <section>
            <SectionHead
              title={t("today.plan_title")}
              meta={tn("today.plan_meta", data.openCount)}
            />
            <div className="grid gap-3 md:grid-cols-2">
              {openItems.map((item, index) => (
                <div
                  key={item.piece.id}
                  className={index === 0 ? "md:col-span-2" : undefined}
                >
                  <PlanCard
                    item={item}
                    day={data.date}
                    rank={index + 1}
                    primary={index === 0}
                  />
                </div>
              ))}
            </div>
          </section>
        ) : null
      ) : null}

      <ReadinessSummary data={data} />
      <StudyStrip ranked={data.ranked} />
      {data.hasAvailability ? <AvailabilityCard data={data} /> : null}
      <DoneSkipped data={data} />
    </div>
  );
}
