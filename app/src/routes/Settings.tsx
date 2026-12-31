import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link } from "react-router";

import {
  getAuditionsQueryKey,
  getMeQueryKey,
  getSettingsOptions,
  getSettingsQueryKey,
  postPasswordChangeMutation,
  putLanguageMutation,
  putProfileInstrumentsMutation,
  putSettingsMutation,
} from "@/client/@tanstack/react-query.gen";
import type { Coeffs, Settings as SettingsData } from "@/client/types.gen";
import { AuditionCard } from "@/components/cards";
import { InstrumentSelector } from "@/components/instruments";
import {
  errorMessage,
  PageHead,
  QueryState,
  toastFailure,
  toastSuccess,
  useLang,
} from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Label, Select } from "@/components/ui/input";
import { useAuth } from "@/lib/auth";
import { fmtNum, LANGS, setLang, t, tn } from "@/lib/i18n";

const LANGUAGE_NAMES: Record<string, string> = {
  en: "English",
  it: "Italiano",
  es: "Español",
  fr: "Français",
  de: "Deutsch",
  pt: "Português",
};
const LANGUAGE_ORDER = ["en", "it", "es", "fr", "de", "pt"];

function humanBytes(bytes: number): string {
  if (bytes >= 1 << 20) return `${fmtNum(bytes / (1 << 20))} MB`;
  if (bytes >= 1 << 10) return `${fmtNum(bytes / (1 << 10))} KB`;
  return `${bytes} B`;
}

function CoeffsForm({
  coeffs,
  pending,
  onSave,
}: {
  coeffs: Coeffs;
  pending: boolean;
  onSave: (values: Coeffs) => void;
}) {
  const [values, setValues] = useState(coeffs);
  const field = (
    key: keyof Coeffs,
    label: string,
    step: string,
    min: string,
  ) => (
    <div className="min-w-0 space-y-2">
      <Label htmlFor={`settings-${key}`}>{label}</Label>
      <Input
        id={`settings-${key}`}
        type="number"
        step={step}
        min={min}
        required
        value={values[key]}
        onChange={(event) =>
          setValues((current) => ({
            ...current,
            [key]: Number(event.target.value),
          }))
        }
      />
    </div>
  );
  return (
    <form
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(values);
      }}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        {field("urgencyK", t("settings.k"), "0.1", "0.1")}
        {field("urgencyHorizon", t("settings.horizon"), "1", "1")}
      </div>
      {field("recencyCap", t("settings.cap"), "0.1", "0.1")}
      <div className="grid gap-4 sm:grid-cols-2">
        {field("diffHorizon", t("settings.diff_horizon"), "0.05", "0.05")}
        {field("diffBoost", t("settings.diff_boost"), "0.025", "0.025")}
      </div>
      <Button
        type="submit"
        disabled={pending}
        className="min-h-11 w-full sm:w-auto"
      >
        {t("common.save")}
      </Button>
    </form>
  );
}

function LanguageForm({
  data,
  pending,
  onSave,
}: {
  data: SettingsData;
  pending: boolean;
  onSave: (language: string) => void;
}) {
  const [choice, setChoice] = useState(data.languageChoice || "auto");
  return (
    <form
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(choice);
      }}
    >
      <div className="space-y-2">
        <Label htmlFor="settings-language">
          {t("settings.language_title")}
        </Label>
        <Select
          id="settings-language"
          value={choice}
          onChange={(event) => setChoice(event.target.value)}
        >
          <option value="auto">{t("settings.lang_auto")}</option>
          {LANGUAGE_ORDER.filter((lang) =>
            (LANGS as readonly string[]).includes(lang),
          ).map((lang) => (
            <option key={lang} value={lang}>
              {LANGUAGE_NAMES[lang]}
            </option>
          ))}
        </Select>
      </div>
      <p className="text-sm text-muted-foreground">
        {t(
          "settings.language_current",
          LANGUAGE_NAMES[data.language] ?? data.language,
        )}
      </p>
      <Button
        type="submit"
        disabled={pending}
        className="min-h-11 w-full sm:w-auto"
      >
        {t("common.save")}
      </Button>
    </form>
  );
}

function PasswordForm({
  pending,
  onSave,
}: {
  pending: boolean;
  onSave: (current: string, next: string) => void;
}) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  return (
    <form
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(current, next);
      }}
    >
      <div className="space-y-2">
        <Label htmlFor="settings-current-password">
          {t("auth.current_password")}
        </Label>
        <Input
          id="settings-current-password"
          type="password"
          autoComplete="current-password"
          required
          value={current}
          onChange={(event) => setCurrent(event.target.value)}
        />
      </div>
      <div className="space-y-2">
        <Label htmlFor="settings-new-password">{t("auth.new_password")}</Label>
        <Input
          id="settings-new-password"
          type="password"
          autoComplete="new-password"
          required
          value={next}
          onChange={(event) => setNext(event.target.value)}
        />
        <p className="text-sm text-muted-foreground">
          {t("auth.password_hint")}
        </p>
      </div>
      <Button
        type="submit"
        disabled={pending}
        className="min-h-11 w-full sm:w-auto"
      >
        {t("settings.password_title")}
      </Button>
    </form>
  );
}

function AccountSection() {
  useLang();
  const { me, logout } = useAuth();
  const queryClient = useQueryClient();
  const saveInstruments = useMutation({
    ...putProfileInstrumentsMutation(),
    onSuccess: (data) => {
      queryClient.setQueryData(getMeQueryKey(), data);
      void queryClient.invalidateQueries({ queryKey: getAuditionsQueryKey() });
      toastSuccess("toast.instruments_saved");
    },
    onError: toastFailure,
  });
  const changePassword = useMutation({
    ...postPasswordChangeMutation(),
    onSuccess: () => toastSuccess("auth.password_changed"),
    onError: toastFailure,
  });
  if (!me) return null;
  const mutationError = saveInstruments.error ?? changePassword.error;
  return (
    <>
      <Card>
        <CardHeader>
          <CardTitle>{t("settings.account_title")}</CardTitle>
          <p className="text-sm text-muted-foreground">{me.email}</p>
        </CardHeader>
        <CardContent>
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            onClick={logout}
          >
            {t("auth.logout")}
          </Button>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("settings.instruments_title")}</CardTitle>
          <p className="text-sm text-muted-foreground">
            {t("settings.instruments_note")}
          </p>
        </CardHeader>
        <CardContent>
          <InstrumentSelector
            key={me.instruments.map((i) => i.id).join(",")}
            initial={me.instruments.map((i) => i.id)}
            pending={saveInstruments.isPending}
            submitLabel={t("common.save")}
            onSave={(instrumentIds) =>
              saveInstruments.mutate({
                body: { instrument_ids: instrumentIds },
              })
            }
          />
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("settings.password_title")}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {mutationError ? (
            <div
              role="alert"
              className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
            >
              {errorMessage(mutationError)}
            </div>
          ) : null}
          <PasswordForm
            pending={changePassword.isPending}
            onSave={(current, next) =>
              changePassword.mutate({
                body: { current_password: current, new_password: next },
              })
            }
          />
        </CardContent>
      </Card>
    </>
  );
}

export default function Settings() {
  useLang();
  const queryClient = useQueryClient();
  const query = useQuery(getSettingsOptions());
  const saveCoeffs = useMutation({
    ...putSettingsMutation(),
    onSuccess: (data) => {
      queryClient.setQueryData(getSettingsQueryKey(), data);
      toastSuccess("toast.settings_saved");
    },
    onError: toastFailure,
  });
  const saveLanguage = useMutation({
    ...putLanguageMutation(),
    onSuccess: (data) => {
      setLang(data.language);
      void queryClient.invalidateQueries({ queryKey: getSettingsQueryKey() });
      toastSuccess("toast.settings_saved");
    },
    onError: toastFailure,
  });

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const data = query.data;
  const coeffs = data.coeffs;
  const mutationError = saveCoeffs.error ?? saveLanguage.error;

  return (
    <div className="mx-auto w-full max-w-3xl space-y-5">
      <PageHead
        overline="settings.overline"
        title={t("nav.settings")}
        subtitle={t("settings.subtitle")}
      />
      {mutationError ? (
        <div
          role="alert"
          className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
        >
          {errorMessage(mutationError)}
        </div>
      ) : null}

      <AccountSection />

      <Card>
        <CardHeader>
          <CardTitle>{t("settings.formula_title")}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3 text-sm">
          <p>{t("settings.formula_pre")}</p>
          <p className="rounded-md bg-secondary p-3 font-medium break-words">
            {t("settings.formula_line")}
          </p>
          <ul className="list-disc space-y-1.5 pl-5">
            <li>
              <strong>{t("score.base_name")}</strong> ={" "}
              {t("settings.base_desc")}
            </li>
            <li>
              <strong>{t("score.urgency_name")}</strong> ={" "}
              {t(
                "settings.urgency_desc",
                fmtNum(coeffs.urgencyK),
                fmtNum(coeffs.urgencyHorizon),
              )}
            </li>
            <li>
              <strong>{t("score.need_name")}</strong> ={" "}
              {t("settings.need_desc")}
            </li>
            <li>
              <strong>{t("score.recency_name")}</strong> ={" "}
              {t("settings.recency_desc", fmtNum(coeffs.recencyCap))}
            </li>
          </ul>
          <p className="text-muted-foreground">{t("settings.top8_note")}</p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("settings.coeffs")}</CardTitle>
        </CardHeader>
        <CardContent>
          <CoeffsForm
            key={JSON.stringify(coeffs)}
            coeffs={coeffs}
            pending={saveCoeffs.isPending}
            onSave={(values) => saveCoeffs.mutate({ body: values })}
          />
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("settings.language_title")}</CardTitle>
          <p className="text-sm text-muted-foreground">
            {t("settings.language_note")}
          </p>
        </CardHeader>
        <CardContent className="space-y-3">
          <LanguageForm
            key={`${data.languageChoice}-${data.language}`}
            data={data}
            pending={saveLanguage.isPending}
            onSave={(language) => saveLanguage.mutate({ body: { language } })}
          />
          {data.recordingsCount > 0 ? (
            <p className="text-sm text-muted-foreground">
              {tn(
                "rec.total",
                data.recordingsCount,
                humanBytes(data.recordingsSizeBytes),
              )}
            </p>
          ) : null}
          <p className="text-sm text-muted-foreground">
            {t("settings.geoip_credit")}
          </p>
        </CardContent>
      </Card>

      <Card className="overflow-hidden">
        <CardHeader className="px-4 py-3">
          <CardTitle>{t("settings.priorities_title")}</CardTitle>
        </CardHeader>
        {data.auditions.length > 0 ? (
          <ul className="divide-y border-t">
            {data.auditions.map((audition) => (
              <AuditionCard key={audition.id} frame="row" audition={audition} />
            ))}
          </ul>
        ) : (
          <p className="border-t px-4 py-3 text-sm text-muted-foreground">
            {t("settings.priorities_empty")}
          </p>
        )}
        <div className="border-t px-4 py-3 text-sm">
          <Link
            className="inline-block font-medium underline-offset-4 hover:underline"
            to="/auditions"
          >
            {t("settings.edit_auditions")}
          </Link>
        </div>
      </Card>
    </div>
  );
}
