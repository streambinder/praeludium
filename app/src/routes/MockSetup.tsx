import { useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";

import {
  getMockSetupOptions,
  postMockMutation,
} from "@/client/@tanstack/react-query.gen";
import { AuditionCard } from "@/components/cards";
import {
  errorMessage,
  PageHead,
  QueryState,
  toastFailure,
  toastSuccess,
  useLang,
} from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Input, Label, Select } from "@/components/ui/input";
import { t } from "@/lib/i18n";

export default function MockSetup() {
  useLang();
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const navigate = useNavigate();
  const query = useQuery(getMockSetupOptions({ path: { id } }));
  const [roundId, setRoundId] = useState("");
  const [mode, setMode] = useState<"all" | "sample">("all");
  const [count, setCount] = useState(5);
  const [bestOnly, setBestOnly] = useState(true);
  const [record, setRecord] = useState(true);

  const create = useMutation({
    ...postMockMutation(),
    onSuccess: (data) => {
      toastSuccess("toast.mock_started");
      navigate(`/auditions/${id}/mock/${data.mock.id}`);
    },
    onError: toastFailure,
  });

  if (query.isPending || query.error) {
    return <QueryState isPending={query.isPending} error={query.error} />;
  }
  const { audition, rounds } = query.data;

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHead title={t("mock.title")} subtitle={t("mock.setup_note")} />
      <AuditionCard audition={audition} className="mb-4" />
      <Card>
        <CardContent className="pt-5">
          <form
            className="space-y-5"
            onSubmit={(event) => {
              event.preventDefault();
              create.mutate({
                path: { id },
                body: {
                  roundId: roundId ? Number(roundId) : null,
                  mode,
                  count: mode === "sample" ? count : null,
                  bestOnly,
                  record,
                },
              });
            }}
          >
            {create.error ? (
              <div
                role="alert"
                className="rounded-md border border-destructive/40 p-3 text-sm"
              >
                {errorMessage(create.error)}
              </div>
            ) : null}
            {rounds.length > 0 ? (
              <div className="space-y-2">
                <Label htmlFor="mock-round">{t("mock.round")}</Label>
                <Select
                  id="mock-round"
                  value={roundId}
                  onChange={(event) => setRoundId(event.target.value)}
                >
                  <option value="">{t("rounds.all")}</option>
                  {rounds.map((round) => (
                    <option key={round.id} value={round.id}>
                      {round.name}
                    </option>
                  ))}
                </Select>
              </div>
            ) : null}
            <fieldset className="space-y-3">
              <label className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-medium">
                <input
                  type="radio"
                  name="mode"
                  value="all"
                  checked={mode === "all"}
                  onChange={() => setMode("all")}
                  className="h-5 w-5 shrink-0 accent-[var(--primary)]"
                />
                {t("mock.all_pieces")}
              </label>
              <label className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-medium">
                <input
                  type="radio"
                  name="mode"
                  value="sample"
                  checked={mode === "sample"}
                  onChange={() => setMode("sample")}
                  className="h-5 w-5 shrink-0 accent-[var(--primary)]"
                />
                {t("mock.sample")}
              </label>
            </fieldset>
            <div className="space-y-2">
              <Label htmlFor="mock-count">{t("mock.sample_count")}</Label>
              <Input
                id="mock-count"
                type="number"
                min={1}
                value={count}
                disabled={mode !== "sample"}
                onChange={(event) =>
                  setCount(Math.max(1, Number(event.target.value) || 1))
                }
              />
            </div>
            <label className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-medium">
              <input
                type="checkbox"
                checked={bestOnly}
                onChange={(event) => setBestOnly(event.target.checked)}
                className="h-5 w-5 shrink-0 accent-[var(--primary)]"
              />
              {t("mock.best_only")}
            </label>
            <label className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-medium">
              <input
                type="checkbox"
                checked={record}
                onChange={(event) => setRecord(event.target.checked)}
                className="h-5 w-5 shrink-0 accent-[var(--primary)]"
              />
              {t("mock.record_take")}
            </label>
            <div className="flex flex-wrap gap-2 pt-1">
              <Button
                type="submit"
                disabled={create.isPending}
                className="min-h-11 flex-1 sm:flex-none"
              >
                {t("mock.start")}
              </Button>
              <Button
                asChild
                variant="secondary"
                className="min-h-11 flex-1 sm:flex-none"
              >
                <Link to={`/auditions/${id}`}>{t("common.cancel")}</Link>
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}
