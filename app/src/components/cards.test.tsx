import { act } from "react";
import { createRoot } from "react-dom/client";
import { renderToString } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";

import type { Audition, Piece } from "@/client/types.gen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { fmtDate, setLang, t, tn } from "@/lib/i18n";
import {
  AuditionCard,
  AuditionChip,
  AuditionChips,
  auditionTitle,
  BADGE_PALETTE,
  PieceCard,
  PrepPin,
} from "./cards";

setLang("en");

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

function audition(partial: Partial<Audition> = {}): Audition {
  return {
    city: "Example City",
    date: "2027-03-14",
    enrolled: true,
    id: 7,
    instrument: "Example Instrument",
    level: 3,
    name: "Example Audition",
    note: "",
    excerpt: "",
    obligationRole: "",
    optional: false,
    past: false,
    prep: 0.68,
    role: "Example Role",
    roundName: "",
    segmentLabels: [],
    theaterName: "Example Theater",
    weight: 3,
    ...partial,
  };
}

function piece(partial: Partial<Piece> = {}): Piece {
  return {
    auditions: [audition()],
    composer: "Example Composer",
    difficulty: 3,
    hasActive: true,
    id: 5,
    kind: "solo",
    level: 3,
    movement: "I. Allegro",
    pool: [],
    prep: 0.72,
    work: "Example Work",
    ...partial,
  };
}

function render(node: React.ReactNode): string {
  return renderToString(
    <TooltipProvider delayDuration={0}>
      <MemoryRouter>{node}</MemoryRouter>
    </TooltipProvider>,
  );
}

describe("PieceCard", () => {
  it("renders title and dot, kind line, then audition chips", () => {
    const html = render(
      <PieceCard piece={piece()} excerpt="bb. 1-48" note="from memory" />,
    );
    expect(html).toContain("Example Composer");
    expect(html).toContain("Example Work");
    expect(html).toContain('href="/diary/piece/5"');
    expect(html).toContain("I. Allegro");
    expect(html).toContain("Example Theater (Example Role)");
    // The dot carries the percent in its label only.
    expect(html).toContain(t("prep.label", 72));
    expect(html).not.toContain(">72<");
    expect(html).not.toContain("2027");
    const name = html.indexOf("Example Work");
    const dot = html.indexOf(t("prep.label", 72));
    const kind = html.indexOf(t("kind.solo"));
    const movement = html.indexOf("I. Allegro");
    const excerpt = html.indexOf("bb. 1-48");
    const note = html.indexOf("from memory");
    const chip = html.indexOf("Example Theater (Example Role)");
    expect(name).toBeLessThan(dot);
    expect(dot).toBeLessThan(kind);
    expect(kind).toBeLessThan(movement);
    expect(movement).toBeLessThan(excerpt);
    expect(excerpt).toBeLessThan(note);
    expect(note).toBeLessThan(chip);
    // Trophy on the audition chip only; the kind chip
    // stays icon-free.
    expect(html.split("lucide-trophy").length - 1).toBe(1);
    expect(html.indexOf("lucide-trophy")).toBeGreaterThan(note);
    expect(html.indexOf("lucide-trophy")).toBeLessThan(chip);
  });

  it("shows no no-active badge; past chips carry the state", () => {
    const html = render(
      <PieceCard
        piece={piece({
          hasActive: false,
          auditions: [audition({ past: true })],
        })}
      />,
    );
    expect(html).not.toContain(t("pieces.no_active"));
    expect(html).toContain(tn("auditions.past_count", 1));
  });

  it("renders pool titles and slots without the identity changing", () => {
    const html = render(
      <PieceCard
        piece={piece()}
        pieces={[piece(), piece({ id: 6, work: "Other Work" })]}
        kind={null}
        badges={<span>pool badge</span>}
        meta={<p>meta line</p>}
        actions={<span>done badge</span>}
        leading={<span>rank</span>}
      >
        <p>controls</p>
      </PieceCard>,
    );
    expect(html).toContain("Other Work");
    expect(html).toContain("pool badge");
    expect(html).toContain("meta line");
    expect(html).toContain("done badge");
    expect(html).toContain("rank");
    expect(html).toContain("controls");
    expect(html).not.toContain(t("kind.solo"));
  });

  it("renders a title override as a list row", () => {
    const html = render(
      <ul>
        <PieceCard
          frame="row"
          title="Diary Entry"
          titleHref="/diary/piece/9"
          prep={0.5}
          level={2}
          movement="II. Adagio"
        />
      </ul>,
    );
    expect(html).toContain("<li");
    expect(html).toContain("Diary Entry");
    expect(html).toContain(t("prep.label", 50));
    expect(html).not.toContain(">50<");
  });

  it("omits the pin without preparation data", () => {
    const html = render(<PieceCard title="Mock Item" />);
    expect(html).toContain("Mock Item");
    expect(html).not.toContain(t("prep.label", 0));
  });
});

describe("AuditionCard", () => {
  it("renders theater and role, then state, city, instrument, date", () => {
    const html = render(<AuditionCard audition={audition()} />);
    expect(html).toContain("Example Theater (Example Role)");
    expect(html).toContain('href="/auditions/7"');
    expect(html).toContain(t("prep.label", 68));
    expect(html).not.toContain(">68<");
    // No priority on the card.
    expect(html).not.toContain(t("settings.priority_word"));
    // No days-left and no linked counts on the card.
    expect(html).not.toContain(tn("days.in", 74));
    expect(html).not.toContain(tn("pieces.linked", 12));
    expect(html).not.toContain(tn("resources.count", 3));
    const name = html.indexOf("Example Theater (Example Role)");
    const dot = html.indexOf(t("prep.label", 68));
    const badge = html.indexOf(t("auditions.enrolled_badge"));
    const city = html.indexOf("Example City");
    const instrument = html.indexOf("Example Instrument");
    const date = html.indexOf(fmtDate(audition().date));
    expect(name).toBeLessThan(dot);
    expect(dot).toBeLessThan(badge);
    expect(badge).toBeLessThan(city);
    expect(city).toBeLessThan(instrument);
    expect(instrument).toBeLessThan(date);
    // One decorative icon in each badge: check, pin, note,
    // calendar in the date badge, right before the date.
    expect(html).toContain("lucide-check");
    expect(html).toContain("lucide-map-pin");
    expect(html).toContain("lucide-music");
    expect(html).toContain("lucide-calendar");
    expect(html.indexOf("lucide-calendar")).toBeGreaterThan(instrument);
    expect(html.indexOf("lucide-calendar")).toBeLessThan(date);
    expect(html).not.toContain("lucide-history");
    expect(html.match(/<svg[^>]*aria-hidden="true"/g)).toHaveLength(4);
  });

  it("shows neither state badge when future and not enrolled", () => {
    const html = render(
      <AuditionCard audition={audition({ enrolled: false })} />,
    );
    expect(html).not.toContain(t("auditions.enrolled_badge"));
    expect(html).not.toContain(t("auditions.past_badge"));
    expect(html).toContain("Example City");
    expect(html).toContain("Example Instrument");
    expect(html).not.toContain("lucide-check");
    expect(html).not.toContain("lucide-history");
    expect(html).toContain("lucide-map-pin");
    expect(html).toContain("lucide-music");
    expect(html).toContain("lucide-calendar");
  });

  it("dims a past audition and shows the past badge first", () => {
    const html = render(<AuditionCard audition={audition({ past: true })} />);
    expect(html).toContain(t("auditions.past_badge"));
    expect(html).toContain("opacity-75");
    expect(html).not.toContain(t("auditions.enrolled_badge"));
    expect(html.indexOf(t("auditions.past_badge"))).toBeLessThan(
      html.indexOf("Example City"),
    );
    expect(html).toContain("lucide-history");
    expect(html).not.toContain("lucide-check");
    expect(html).toContain("lucide-calendar");
  });

  it("renders slots and a meta override", () => {
    const html = render(
      <AuditionCard
        name="Readiness Row"
        href="/auditions/7"
        prep={0.68}
        meta={<p>custom meta</p>}
        leading={<span>handle</span>}
      >
        <p>progress</p>
      </AuditionCard>,
    );
    expect(html).toContain("Readiness Row");
    expect(html).toContain("custom meta");
    expect(html).toContain("handle");
    expect(html).toContain("progress");
  });
});

describe("AuditionChip", () => {
  it("shows the round and an inert pin on request", () => {
    const html = render(
      <AuditionChip
        audition={{
          name: "Example Audition",
          prep: 0.5,
          level: 2,
          roundName: "Final",
        }}
        inertPin
      />,
    );
    expect(html).toContain("Final");
    expect(html).not.toContain("<button");
    // One decorative trophy icon before the name; the
    // diary filter chip inherits it from AuditionChip.
    expect(html).toContain("lucide-trophy");
    expect(html.match(/<svg[^>]*aria-hidden="true"/g)).toHaveLength(1);
    expect(html.indexOf("lucide-trophy")).toBeLessThan(
      html.indexOf("Example Audition"),
    );
  });

  it("fills the selected filter chip", () => {
    const html = render(
      <AuditionChip
        audition={{ name: "Example", prep: 0.5, level: 2, past: true }}
        selected
        inertPin
      />,
    );
    expect(html).toContain("bg-primary");
  });
});

describe("AuditionChips", () => {
  it("orders enrolled, future, then one past count chip", () => {
    const html = render(
      <AuditionChips
        auditions={[
          audition({ id: 2, theaterName: "Future Open", enrolled: false }),
          audition({ id: 3, theaterName: "Past One", past: true }),
          audition({ id: 1, theaterName: "Future Enrolled", enrolled: true }),
          audition({ id: 4, theaterName: "Past Two", past: true }),
        ]}
      />,
    );
    const enrolled = html.indexOf("Future Enrolled");
    const future = html.indexOf("Future Open");
    const past = html.indexOf(tn("auditions.past_count", 2));
    expect(enrolled).toBeGreaterThanOrEqual(0);
    expect(enrolled).toBeLessThan(future);
    expect(future).toBeLessThan(past);
    expect(html).not.toContain("Past One");
    expect(html).not.toContain("Past Two");
    // No chip carries a border. State reads by fill
    // alone, from the fixed palette: the enrolled chip
    // is green-tinted, and the future chip without
    // enrollment and the past count chip share the
    // warm taupe, twice.
    expect(html).not.toContain("border-primary");
    expect(html.split("border-transparent").length - 1).toBe(3);
    expect(html).toContain("bg-[#dbead6]");
    expect(html.split("bg-[#ece5d8]").length - 1).toBe(2);
    // Trophy on every chip, past count included.
    expect(html.split("lucide-trophy").length - 1).toBe(3);
  });
});

describe("BADGE_PALETTE", () => {
  it("gives every badge type one fixed, distinct color", () => {
    const entries = Object.values(BADGE_PALETTE);
    // Instrument and the selected filter chip share the
    // solid primary by design; every other type differs.
    expect(new Set(entries).size).toBe(entries.length - 1);
    expect(BADGE_PALETTE.instrument).toBe(BADGE_PALETTE.auditionSelected);
    for (const entry of entries) {
      expect(entry).toContain("border-transparent");
    }
  });

  it("colors the kind chip by type, not by variant", () => {
    // Solo and excerpt are variants of one badge type:
    // same palette entry, only the label differs.
    expect(render(<PieceCard piece={piece()} />)).toContain("bg-[#f4e5c3]");
    const excerpt = render(<PieceCard piece={piece({ kind: "excerpt" })} />);
    expect(excerpt).toContain("bg-[#f4e5c3]");
    expect(excerpt).not.toContain("bg-[#f3dccf]");
  });

  it("colors each audition card badge by type", () => {
    const html = render(<AuditionCard audition={audition()} />);
    expect(html).toContain("bg-[#2a7147]");
    expect(html).toContain("bg-[#e6ead2]");
    expect(html).toContain("bg-primary text-primary-foreground");
    expect(html).toContain("bg-[#dde6ee]");
    const past = render(
      <AuditionCard audition={audition({ past: true, enrolled: false })} />,
    );
    expect(past).toContain("bg-[#e3e4e0]");
  });
});

describe("auditionTitle and link excerpt", () => {
  it("keeps the obligation role in the title", () => {
    expect(auditionTitle(audition({ obligationRole: "Second Role" }))).toBe(
      "Example Theater (Example Role, obbligo Second Role)",
    );
  });

  it("defaults excerpt and note from the enrolled link", () => {
    const html = render(
      <PieceCard
        piece={piece({
          auditions: [
            audition({ id: 8, enrolled: false, excerpt: "other bars" }),
            audition({ excerpt: "bb. 9-20", note: "link note" }),
          ],
        })}
      />,
    );
    expect(html).toContain("bb. 9-20");
    expect(html).toContain("link note");
    expect(html).not.toContain("other bars");
  });
});

describe("PrepPin tooltip", () => {
  it("portals above a scroll strip on touch tap, second tap closes", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    await act(async () => {
      root.render(
        <TooltipProvider delayDuration={0}>
          {/* The study strip: its overflow-x clips any
              tooltip rendered inside it. */}
          <div className="overflow-x-auto">
            <PrepPin prep={0.79} level={3} />
          </div>
        </TooltipProvider>,
      );
    });
    const pin = container.querySelector("button");
    if (!pin) throw new Error("pin button missing");
    // No native title: it would double the tooltip.
    expect(pin.getAttribute("title")).toBeNull();
    expect(document.querySelector('[role="tooltip"]')).toBeNull();

    async function tap() {
      await act(async () => {
        const down = new window.MouseEvent("pointerdown", {
          bubbles: true,
        });
        Object.defineProperty(down, "pointerType", { value: "touch" });
        pin?.dispatchEvent(down);
        pin?.dispatchEvent(new window.MouseEvent("click", { bubbles: true }));
        await new Promise((resolve) => requestAnimationFrame(resolve));
      });
    }

    await tap();
    const tooltip = document.querySelector('[role="tooltip"]');
    expect(tooltip?.textContent).toBe(t("prep.label", 79));
    // Portaled to the document root: outside the strip
    // that clipped the old absolute tooltip.
    expect(container.contains(tooltip)).toBe(false);
    expect(document.body.contains(tooltip)).toBe(true);

    await tap();
    expect(document.querySelector('[role="tooltip"]')).toBeNull();

    await act(async () => root.unmount());
    container.remove();
  });
});
