import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { getInstrumentsOptions } from "@/client/@tanstack/react-query.gen";
import { QueryState, useLang } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/**
 * Instrument multi-select shared by first setup and
 * settings. At least one selection is required (FR-036).
 */
export function InstrumentSelector({
  initial,
  pending,
  submitLabel,
  onSave,
}: {
  initial: number[];
  pending: boolean;
  submitLabel: string;
  onSave: (instrumentIds: number[]) => void;
}) {
  useLang();
  const query = useQuery(getInstrumentsOptions());
  const [selected, setSelected] = useState<number[]>(initial);
  const [touched, setTouched] = useState(false);

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }

  const toggle = (id: number) => {
    setTouched(true);
    setSelected((current) =>
      current.includes(id)
        ? current.filter((value) => value !== id)
        : [...current, id],
    );
  };
  const empty = selected.length === 0;

  return (
    <form
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        setTouched(true);
        if (!empty) onSave(selected);
      }}
    >
      <div className="space-y-2">
        {query.data.map((instrument) => {
          const checked = selected.includes(instrument.id);
          return (
            <label
              key={instrument.id}
              className={cn(
                "flex min-h-11 cursor-pointer items-center gap-3 rounded-md border px-3 py-2 text-sm font-medium",
                checked && "border-primary bg-secondary",
              )}
            >
              <input
                type="checkbox"
                className="h-4 w-4 accent-primary"
                checked={checked}
                onChange={() => toggle(instrument.id)}
              />
              {instrument.name}
            </label>
          );
        })}
      </div>
      {touched && empty ? (
        <p role="alert" className="text-sm text-destructive">
          {t("auth.instruments_required")}
        </p>
      ) : null}
      <Button
        type="submit"
        disabled={pending || empty}
        className="min-h-11 w-full sm:w-auto"
      >
        {submitLabel}
      </Button>
    </form>
  );
}
