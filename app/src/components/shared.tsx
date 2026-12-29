import { useSyncExternalStore } from "react";
import { toast } from "sonner";

import { getLang, type MessageKey, subscribeLang, t } from "@/lib/i18n";
import { getTheme, subscribeTheme } from "@/lib/theme";
import { cn } from "@/lib/utils";

export function useLang(): string {
  return useSyncExternalStore(subscribeLang, getLang, getLang);
}

export function useTheme() {
  return useSyncExternalStore(subscribeTheme, getTheme, getTheme);
}

export function PageHead({
  overline,
  title,
  subtitle,
}: {
  overline?: MessageKey;
  title: string;
  subtitle?: string;
}) {
  useLang();
  return (
    <header className="mb-5">
      {overline ? (
        <p className="text-xs font-semibold tracking-[0.18em] text-primary uppercase">
          {t(overline)}
        </p>
      ) : null}
      <h1 className="font-display text-3xl font-semibold tracking-tight sm:text-4xl">
        {title}
      </h1>
      {subtitle ? (
        <p className="mt-1 text-sm text-muted-foreground">{subtitle}</p>
      ) : null}
    </header>
  );
}

export function QueryState({
  isPending,
  error,
}: {
  isPending: boolean;
  error: unknown;
}) {
  useLang();
  if (isPending) {
    return (
      <div className="space-y-3" aria-busy="true">
        {[0, 1, 2].map((i) => (
          <div
            key={i}
            className="h-24 animate-pulse rounded-lg border bg-card"
          />
        ))}
      </div>
    );
  }
  if (error) {
    return (
      <div
        role="alert"
        className="rounded-lg border border-destructive/40 bg-card p-5 text-sm"
      >
        {errorMessage(error)}
      </div>
    );
  }
  return null;
}

export function errorMessage(error: unknown): string {
  if (error && typeof error === "object") {
    const body = error as { message?: string; messageKey?: string };
    if (body.messageKey) {
      const text = t(body.messageKey as MessageKey);
      if (text !== body.messageKey) return text;
    }
    if (body.message) return body.message;
  }
  return t("err.internal" as MessageKey) === "err.internal"
    ? "Error"
    : t("err.internal" as MessageKey);
}

/** Confirmation toast for a successful form submission. */
export function toastSuccess(key: MessageKey): void {
  toast.success(t(key));
}

/** Error toast for a failed form submission; fields stay. */
export function toastFailure(error: unknown): void {
  toast.error(errorMessage(error));
}

export function Empty({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground",
        className,
      )}
    >
      {children}
    </div>
  );
}
