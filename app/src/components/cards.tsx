import { Calendar, Check, History, MapPin, Music, Trophy } from "lucide-react";
import * as React from "react";
import { Link } from "react-router";

import type { Audition, DayMock, Piece } from "@/client/types.gen";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { fmtDate, fmtNum, type MessageKey, t, tn } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/**
 * The one piece card and the one audition card, cycle 024.
 *
 * Identity block, identical on every surface, modelled on
 * the compact /pieces row. Piece, three lines: title link
 * and preparation dot; kind chip, movement, excerpt and
 * note; then the audition chips. Audition: theater and
 * role as the title, preparation dot; then the state,
 * city and instrument badges, each with its icon, and
 * the date. No priority
 * shows on the card. The dot is the only
 * preparation figure; no percent shows. Context extras
 * (plan controls, session lines, a drag handle, a rank)
 * enter through the leading, badges, meta, actions and
 * children slots. A slot never redesigns the identity
 * block.
 *
 * frame "row" renders a list item for a divide-y list;
 * frame "card" renders a standalone card. Both carry the
 * same px-4 py-3 density.
 */

const LEVEL_BG = ["#ede9dc", "#dfe6cf", "#b7cda2", "#7ea26d", "#4c6b43"];

/**
 * The fixed badge palette, one color per badge type on
 * both cards, cycle 024. This map is the single source:
 * call sites name the type, never a color. Each entry is
 * a muted tinted fill with darker text of the same hue,
 * one saturation family, tuned to the warm theme; the
 * dark fill and text ride along. Text contrast is at
 * least 4.7:1 in both themes. Semantics: enrollment is
 * the green family, solid on the audition card and
 * tinted on the piece chip; past is desaturated grey;
 * a future audition without enrollment and the past
 * count share the warm taupe, by the owner's rule. The
 * selected filter chip is the solid primary, the one
 * state that wins over the type colors. A type never
 * changes color by variant: solo and excerpt share the
 * kind color. State distinctions the owner ordered
 * (enrolled against other, enrolled against past)
 * stay.
 */
export const BADGE_PALETTE = {
  /**
   * Piece kind: gold. One type, one color; the solo
   * and excerpt variants share it, only the label
   * differs.
   */
  kind: "border-transparent bg-[#f4e5c3] text-[#77500f] dark:bg-[#40331c] dark:text-[#ecc987]",
  /** Audition chip, enrolled upcoming: green tint. */
  auditionEnrolled:
    "border-transparent bg-[#dbead6] text-[#245c38] dark:bg-[#1f3527] dark:text-[#93d3a8]",
  /** Audition chip, every other state: warm taupe. */
  auditionOther:
    "border-transparent bg-[#ece5d8] text-[#6b5f4c] dark:bg-[#322b21] dark:text-[#c4b69c]",
  /** Diary filter chip, selected: solid primary. */
  auditionSelected: "border-transparent bg-primary text-primary-foreground",
  /** Audition state, enrolled: solid green. */
  enrolled:
    "border-transparent bg-[#2a7147] text-white dark:bg-[#1e5636] dark:text-white",
  /** Audition state, past: cool grey. */
  past: "border-transparent bg-[#e3e4e0] text-[#5d625c] dark:bg-[#2a2d2a] dark:text-[#b4b8b1]",
  /** Audition city: olive. */
  city: "border-transparent bg-[#e6ead2] text-[#55602e] dark:bg-[#30361f] dark:text-[#c2cf92]",
  /** Audition instrument: solid primary brown, the atom. */
  instrument: "border-transparent bg-primary text-primary-foreground",
  /** Audition date: slate. */
  date: "border-transparent bg-[#dde6ee] text-[#33546e] dark:bg-[#22303d] dark:text-[#a8c6dd]",
} as const;

export type BadgeType = keyof typeof BADGE_PALETTE;

export function prepColor(level: number): string {
  return LEVEL_BG[Math.min(4, Math.max(0, Math.round(level)))];
}

export function prepPct(prep: number): number {
  return Math.round(prep * 100);
}

export function kindLabel(kind: string): string {
  const key = `kind.${kind}` as MessageKey;
  const text = t(key);
  return text === key ? kind : text;
}

/**
 * Preparation dot with percentage tooltip (hover, focus,
 * tap). The tooltip is the Radix one: its content
 * portals to the document root, so it paints above
 * every surface and no scroll strip, card or chip can
 * clip it. The native title stays off the button: it
 * would double the tooltip.
 */
export function PrepPin({
  prep,
  level,
  className,
  align = "right",
  inert = false,
}: {
  prep: number;
  level: number;
  className?: string;
  /** Tooltip side: pins at the left edge open rightward. */
  align?: "left" | "right";
  /** Static dot, for pins inside a link or another control. */
  inert?: boolean;
}) {
  const label = t("prep.label", prepPct(prep));
  // Radix opens on hover and keyboard focus, and a
  // click closes: a touch tap would never show the
  // percent. The pin keeps the tap: a touch pointer
  // down on a closed pin reopens it after the click
  // close lands; a second tap, or a tap elsewhere
  // blurring the button, closes it again.
  const [open, setOpen] = React.useState(false);
  const touchTap = React.useRef(false);
  if (inert) {
    return (
      <span
        role="img"
        aria-label={label}
        title={label}
        className={cn(
          "inline-block h-2.5 w-2.5 shrink-0 rounded-full",
          "shadow-[inset_0_0_0_1px_rgb(33_28_21/22%)]",
          className,
        )}
        style={{ backgroundColor: prepColor(level) }}
      />
    );
  }
  return (
    <Tooltip open={open} onOpenChange={setOpen}>
      <TooltipTrigger asChild>
        <button
          type="button"
          aria-label={label}
          onPointerDown={(event) => {
            touchTap.current = event.pointerType !== "mouse" && !open;
          }}
          onClick={() => {
            if (touchTap.current) {
              requestAnimationFrame(() => setOpen(true));
            }
          }}
          className={cn(
            "inline-flex shrink-0 cursor-pointer items-center rounded-full p-0.5",
            "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
            className,
          )}
        >
          <span
            aria-hidden="true"
            className="block h-2.5 w-2.5 rounded-full shadow-[inset_0_0_0_1px_rgb(33_28_21/22%)]"
            style={{ backgroundColor: prepColor(level) }}
          />
        </button>
      </TooltipTrigger>
      <TooltipContent
        side="top"
        align={align === "left" ? "start" : "end"}
        collisionPadding={8}
      >
        {label}
      </TooltipContent>
    </Tooltip>
  );
}

/**
 * The audition title everywhere: theater, then role in
 * parentheses. The API name embeds the instrument too;
 * the card shows the instrument as its own badge, so
 * the title composes from the theater and role fields.
 */
export function auditionTitle(audition: {
  name: string;
  theaterName?: string;
  role?: string;
  obligationRole?: string;
}): string {
  const theater = audition.theaterName?.trim();
  if (!theater) return audition.name;
  const role = audition.role?.trim();
  const obligation = audition.obligationRole?.trim();
  // The obligation role rides in the derived API name;
  // keep it in the title so no surface loses it.
  const inside = [role, obligation ? `obbligo ${obligation}` : ""]
    .filter(Boolean)
    .join(", ");
  return inside ? `${theater} (${inside})` : theater;
}

export interface AuditionChipData {
  name: string;
  prep: number;
  level: number;
  past?: boolean;
  enrolled?: boolean;
  roundName?: string;
}

/**
 * The one audition chip, everywhere: trophy icon,
 * audition name and preparation dot. No chip carries a
 * border; state reads by fill alone, from the fixed
 * badge palette. An enrolled upcoming audition carries
 * the green tint. Every other chip shares the warm
 * taupe: a future audition without enrollment, a past
 * audition, and the past-count chip in AuditionChips.
 * The selected filter state, solid primary, wins over
 * all of these.
 */
export function AuditionChip({
  audition,
  selected,
  inertPin = false,
  className,
}: {
  audition: AuditionChipData;
  /** Filter-chip state: filled when selected. */
  selected?: boolean;
  inertPin?: boolean;
  className?: string;
}) {
  return (
    <Badge
      variant="secondary"
      className={cn(
        "max-w-full gap-1 align-middle",
        selected
          ? BADGE_PALETTE.auditionSelected
          : !audition.past && audition.enrolled
            ? BADGE_PALETTE.auditionEnrolled
            : BADGE_PALETTE.auditionOther,
        className,
      )}
    >
      <Trophy aria-hidden="true" className="h-3 w-3 shrink-0" />
      <span className="truncate" title={audition.name}>
        {audition.name}
      </span>
      {audition.roundName ? <span>· {audition.roundName}</span> : null}
      <PrepPin
        prep={audition.prep}
        level={audition.level}
        inert={inertPin}
        className={inertPin ? undefined : "-mr-1"}
      />
    </Badge>
  );
}

/**
 * The audition chips of a piece, in the standard order:
 * enrolled upcoming auditions first, then future
 * auditions without enrollment, then one chip that
 * counts the past auditions, colored as the future
 * chips without enrollment. Each group sorts by
 * date. Past auditions never show one by one.
 */
export function AuditionChips({
  auditions,
  className,
}: {
  auditions: Audition[];
  className?: string;
}) {
  if (auditions.length === 0) return null;
  const byDate = (a: Audition, b: Audition) => a.date.localeCompare(b.date);
  const enrolled = auditions.filter((a) => !a.past && a.enrolled).sort(byDate);
  const future = auditions.filter((a) => !a.past && !a.enrolled).sort(byDate);
  const pastCount = auditions.filter((a) => a.past).length;
  return (
    <div className={cn("flex flex-wrap gap-1.5", className)}>
      {[...enrolled, ...future].map((audition) => (
        <AuditionChip
          key={`${audition.id}-${audition.roundId ?? 0}`}
          audition={{ ...audition, name: auditionTitle(audition) }}
        />
      ))}
      {pastCount > 0 ? (
        <Badge
          variant="secondary"
          className={cn("gap-1 align-middle", BADGE_PALETTE.auditionOther)}
        >
          <Trophy aria-hidden="true" className="h-3 w-3 shrink-0" />
          {tn("auditions.past_count", pastCount)}
        </Badge>
      ) : null}
    </div>
  );
}

type Frame = "card" | "row";

function frameClass(frame: Frame, className?: string): string {
  return cn(frame === "card" && "px-4 py-3", className);
}

export interface PieceCardProps
  extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  /** Representative piece: prep, kind, movement, auditions. */
  piece?: Piece;
  /** Title links for a choice pool; defaults to [piece]. */
  pieces?: Piece[];
  /** Title override when no full piece is at hand. */
  title?: React.ReactNode;
  titleHref?: string;
  titleAs?: "p" | "h3";
  prep?: number;
  level?: number;
  /** Kind badge; undefined takes piece.kind, null hides it. */
  kind?: string | null;
  movement?: string;
  /**
   * Excerpt text for the second line. Undefined takes
   * the excerpt of the first enrolled upcoming link
   * that carries one, in chip order; empty hides it. A
   * surface with its own link passes that link's text.
   */
  excerpt?: string;
  /** Note for the second line; same default as excerpt. */
  note?: string;
  /** Audition chips; undefined takes piece.auditions. */
  auditions?: Audition[];
  leading?: React.ReactNode;
  /** Badges on the title line, after the preparation dot. */
  titleBadges?: React.ReactNode;
  /** Badges at the end of the second line. */
  badges?: React.ReactNode;
  /** Extra meta lines under the audition chips. */
  meta?: React.ReactNode;
  /** Right end of the title line. */
  actions?: React.ReactNode;
  frame?: Frame;
  children?: React.ReactNode;
}

export const PieceCard = React.forwardRef<HTMLElement, PieceCardProps>(
  function PieceCard(
    {
      piece,
      pieces,
      title,
      titleHref,
      titleAs = "p",
      prep,
      level,
      kind,
      movement,
      excerpt,
      note,
      auditions,
      leading,
      titleBadges,
      badges,
      meta,
      actions,
      frame = "card",
      className,
      children,
      ...rest
    },
    ref,
  ) {
    const titlePieces = pieces ?? (piece ? [piece] : []);
    const shownPrep = prep ?? piece?.prep;
    const shownLevel = level ?? piece?.level;
    const shownKind = kind === undefined ? (piece?.kind ?? null) : kind;
    const shownMovement = movement ?? piece?.movement ?? "";
    const shownAuditions = auditions ?? piece?.auditions ?? [];
    // Excerpt and note live on the piece-audition link.
    // Without a caller link, the first enrolled upcoming
    // link that carries each text speaks for the card,
    // in the same order as the chips.
    const enrolledLinks = shownAuditions
      .filter((a) => !a.past && a.enrolled)
      .sort((a, b) => a.date.localeCompare(b.date));
    const shownExcerpt =
      excerpt ?? enrolledLinks.find((a) => a.excerpt)?.excerpt ?? "";
    const shownNote = note ?? enrolledLinks.find((a) => a.note)?.note ?? "";
    const detailParts = [shownMovement, shownExcerpt, shownNote].filter(
      Boolean,
    );
    const Title = titleAs;
    const body = (
      <>
        <div className="flex items-start gap-3">
          {leading}
          <div className="min-w-0 flex-1">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1 leading-snug">
                <Title className="inline font-medium break-words">
                  {title !== undefined ? (
                    titleHref ? (
                      <Link
                        to={titleHref}
                        className="hover:text-primary hover:underline hover:underline-offset-4"
                      >
                        {title}
                      </Link>
                    ) : (
                      title
                    )
                  ) : (
                    titlePieces.map((entry, index) => (
                      <span key={entry.id}>
                        {index > 0 ? " · " : null}
                        <Link
                          to={`/diary/piece/${entry.id}`}
                          className="hover:text-primary hover:underline hover:underline-offset-4"
                        >
                          {entry.composer} — {entry.work}
                        </Link>
                      </span>
                    ))
                  )}
                </Title>
                {shownPrep !== undefined && shownLevel !== undefined ? (
                  <PrepPin
                    prep={shownPrep}
                    level={shownLevel}
                    className="ml-1.5 align-middle"
                  />
                ) : null}
                {titleBadges ? (
                  <span className="ml-2 inline-flex flex-wrap items-center gap-1.5 align-middle">
                    {titleBadges}
                  </span>
                ) : null}
              </div>
              {actions ? <div className="shrink-0">{actions}</div> : null}
            </div>
            {shownKind || detailParts.length > 0 || badges ? (
              <div className="mt-1.5 text-sm leading-relaxed text-muted-foreground">
                {shownKind ? (
                  <Badge
                    variant="secondary"
                    className={cn("mr-2 align-middle", BADGE_PALETTE.kind)}
                  >
                    {kindLabel(shownKind)}
                  </Badge>
                ) : null}
                {detailParts.length > 0 ? (
                  <span>
                    {shownKind ? "· " : null}
                    {detailParts.join(" · ")}
                  </span>
                ) : null}
                {badges ? (
                  <span className="ml-2 inline-flex flex-wrap items-center gap-1.5 align-middle">
                    {badges}
                  </span>
                ) : null}
              </div>
            ) : null}
            <AuditionChips auditions={shownAuditions} className="mt-1.5" />
            {meta ? (
              <div className="mt-1 space-y-1 text-sm text-muted-foreground">
                {meta}
              </div>
            ) : null}
          </div>
        </div>
        {children ? <div className="mt-3 space-y-3">{children}</div> : null}
      </>
    );
    if (frame === "row") {
      return (
        <li
          ref={ref as React.Ref<HTMLLIElement>}
          className={cn("px-4 py-3", className)}
          {...rest}
        >
          {body}
        </li>
      );
    }
    return (
      <Card
        ref={ref as React.Ref<HTMLDivElement>}
        className={frameClass(frame, className)}
        {...rest}
      >
        {body}
      </Card>
    );
  },
);

export interface AuditionCardProps
  extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  audition?: Audition;
  /** Title override; default is theater and role. */
  name?: string;
  href?: string;
  titleAs?: "p" | "h3";
  prep?: number;
  level?: number;
  past?: boolean;
  /** Meta override; replaces the generated meta lines. */
  meta?: React.ReactNode;
  leading?: React.ReactNode;
  /** Badges on the title line, after the state badges. */
  titleBadges?: React.ReactNode;
  /** Right end of the title line. */
  actions?: React.ReactNode;
  frame?: Frame;
  children?: React.ReactNode;
}

export const AuditionCard = React.forwardRef<HTMLElement, AuditionCardProps>(
  function AuditionCard(
    {
      audition,
      name,
      href,
      titleAs = "p",
      prep,
      level,
      past,
      meta,
      leading,
      titleBadges,
      actions,
      frame = "card",
      className,
      children,
      ...rest
    },
    ref,
  ) {
    const shownName = name ?? (audition ? auditionTitle(audition) : "");
    const shownHref =
      href ?? (audition ? `/auditions/${audition.id}` : undefined);
    const shownPrep = prep ?? audition?.prep;
    const shownLevel = level ?? audition?.level;
    const shownPast = past ?? audition?.past ?? false;
    const Title = titleAs;
    const body = (
      <>
        <div className="flex items-start gap-3">
          {leading}
          <div className="min-w-0 flex-1">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1 leading-snug">
                <Title className="inline font-medium break-words">
                  {shownHref ? (
                    <Link
                      to={shownHref}
                      className="hover:text-primary hover:underline hover:underline-offset-4"
                    >
                      {shownName}
                    </Link>
                  ) : (
                    shownName
                  )}
                </Title>
                {shownPrep !== undefined && shownLevel !== undefined ? (
                  <PrepPin
                    prep={shownPrep}
                    level={shownLevel}
                    className="ml-1.5 align-middle"
                  />
                ) : null}
                {titleBadges ? (
                  <span className="ml-2 inline-flex flex-wrap items-center gap-1.5 align-middle">
                    {titleBadges}
                  </span>
                ) : null}
              </div>
              {actions ? <div className="shrink-0">{actions}</div> : null}
            </div>
            {meta !== undefined ? (
              meta ? (
                <div className="mt-1 space-y-1 text-sm text-muted-foreground">
                  {meta}
                </div>
              ) : null
            ) : audition ? (
              <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
                {shownPast ? (
                  <Badge
                    variant="secondary"
                    className={cn("gap-1", BADGE_PALETTE.past)}
                  >
                    <History aria-hidden="true" className="h-3 w-3" />
                    {t("auditions.past_badge")}
                  </Badge>
                ) : audition.enrolled ? (
                  <Badge
                    variant="secondary"
                    className={cn("gap-1", BADGE_PALETTE.enrolled)}
                  >
                    <Check aria-hidden="true" className="h-3 w-3" />
                    {t("auditions.enrolled_badge")}
                  </Badge>
                ) : null}
                {audition.city ? (
                  <Badge
                    variant="secondary"
                    className={cn("gap-1", BADGE_PALETTE.city)}
                  >
                    <MapPin aria-hidden="true" className="h-3 w-3" />
                    {audition.city}
                  </Badge>
                ) : null}
                {audition.instrument ? (
                  <Badge
                    variant="secondary"
                    className={cn("gap-1", BADGE_PALETTE.instrument)}
                  >
                    <Music aria-hidden="true" className="h-3 w-3" />
                    {audition.instrument}
                  </Badge>
                ) : null}
                <Badge
                  variant="secondary"
                  className={cn("gap-1 whitespace-nowrap", BADGE_PALETTE.date)}
                >
                  <Calendar aria-hidden="true" className="h-3 w-3 shrink-0" />
                  {fmtDate(audition.date)}
                </Badge>
              </div>
            ) : null}
          </div>
        </div>
        {children ? <div className="mt-3 space-y-3">{children}</div> : null}
      </>
    );
    if (frame === "row") {
      return (
        <li
          ref={ref as React.Ref<HTMLLIElement>}
          className={cn("px-4 py-3", shownPast && "opacity-75", className)}
          {...rest}
        >
          {body}
        </li>
      );
    }
    return (
      <Card
        ref={ref as React.Ref<HTMLDivElement>}
        className={frameClass(frame, cn(shownPast && "opacity-75", className))}
        {...rest}
      >
        {body}
      </Card>
    );
  },
);

/**
 * The one mock entry, linking to its summary: the diary day
 * row and the homepage done card render this same entry.
 * frame "row" is a list item for a divide-y list; frame
 * "card" is a standalone card. The whole entry is the link.
 */
export function MockCard({
  mock,
  frame = "card",
}: {
  mock: DayMock;
  frame?: Frame;
}) {
  const body = (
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
  );
  if (frame === "row") {
    return <li>{body}</li>;
  }
  return <Card className="overflow-hidden">{body}</Card>;
}
