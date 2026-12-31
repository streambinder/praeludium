import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";

import {
  getMeQueryKey,
  postLoginMutation,
  postPasswordResetConfirmMutation,
  postPasswordResetMutation,
  postRegisterMutation,
  postResendMutation,
  postVerifyMutation,
  putProfileInstrumentsMutation,
} from "@/client/@tanstack/react-query.gen";
import { InstrumentSelector } from "@/components/instruments";
import { errorMessage, toastFailure, useLang } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Label } from "@/components/ui/input";
import { errorCode, useAuth } from "@/lib/auth";
import { getLang, type MessageKey, t } from "@/lib/i18n";

function AuthCard({
  title,
  children,
}: {
  title: MessageKey;
  children: ReactNode;
}) {
  useLang();
  return (
    <div className="mx-auto w-full max-w-md pt-6 sm:pt-12">
      <Card>
        <CardHeader>
          <CardTitle className="font-display text-2xl">{t(title)}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">{children}</CardContent>
      </Card>
    </div>
  );
}

function Alert({ children }: { children: ReactNode }) {
  return (
    <div
      role="alert"
      className="rounded-md border border-destructive/40 bg-card p-3 text-sm"
    >
      {children}
    </div>
  );
}

function Notice({ children }: { children: ReactNode }) {
  return (
    <div role="status" className="rounded-md border bg-secondary p-3 text-sm">
      {children}
    </div>
  );
}

function EmailField({
  id,
  value,
  onChange,
}: {
  id: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{t("auth.email")}</Label>
      <Input
        id={id}
        type="email"
        autoComplete="email"
        required
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

function PasswordField({
  id,
  label,
  autoComplete,
  value,
  onChange,
  hint,
}: {
  id: string;
  label: MessageKey;
  autoComplete: string;
  value: string;
  onChange: (value: string) => void;
  hint?: boolean;
}) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{t(label)}</Label>
      <Input
        id={id}
        type="password"
        autoComplete={autoComplete}
        required
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
      {hint ? (
        <p className="text-sm text-muted-foreground">
          {t("auth.password_hint")}
        </p>
      ) : null}
    </div>
  );
}

const linkClass = "font-medium underline-offset-4 hover:underline";

export function LoginPage() {
  useLang();
  const { emailEnabled, registrationsEnabled } = useAuth();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const [mode, setMode] = useState<"login" | "reset">("login");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [resetSent, setResetSent] = useState(false);

  const login = useMutation({
    ...postLoginMutation(),
    onSuccess: (me) => {
      queryClient.setQueryData(getMeQueryKey(), me);
      navigate(me.profile_complete ? "/" : "/setup");
    },
  });
  const reset = useMutation({
    ...postPasswordResetMutation(),
    onSuccess: () => setResetSent(true),
  });

  if (mode === "reset") {
    return (
      <AuthCard title="auth.reset_title">
        {resetSent ? <Notice>{t("auth.generic_message")}</Notice> : null}
        {reset.error ? <Alert>{errorMessage(reset.error)}</Alert> : null}
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            reset.mutate({ body: { email } });
          }}
        >
          <EmailField id="reset-email" value={email} onChange={setEmail} />
          <Button
            type="submit"
            disabled={reset.isPending}
            className="min-h-11 w-full"
          >
            {t("auth.reset_submit")}
          </Button>
        </form>
        <button
          type="button"
          className={linkClass}
          onClick={() => setMode("login")}
        >
          {t("auth.back_to_login")}
        </button>
      </AuthCard>
    );
  }

  return (
    <AuthCard title="auth.login_title">
      {login.error ? <Alert>{errorMessage(login.error)}</Alert> : null}
      <form
        className="space-y-4"
        onSubmit={(event) => {
          event.preventDefault();
          login.mutate({ body: { email, password } });
        }}
      >
        <EmailField id="login-email" value={email} onChange={setEmail} />
        <PasswordField
          id="login-password"
          label="auth.password"
          autoComplete="current-password"
          value={password}
          onChange={setPassword}
        />
        <Button
          type="submit"
          disabled={login.isPending}
          className="min-h-11 w-full"
        >
          {t("auth.login_submit")}
        </Button>
      </form>
      <div className="flex flex-wrap gap-x-4 gap-y-2 text-sm">
        {emailEnabled ? (
          <button
            type="button"
            className={linkClass}
            onClick={() => setMode("reset")}
          >
            {t("auth.forgot_password")}
          </button>
        ) : null}
        {registrationsEnabled ? (
          <Link className={linkClass} to="/register">
            {t("auth.create_account")}
          </Link>
        ) : null}
      </div>
    </AuthCard>
  );
}

export function RegisterPage() {
  useLang();
  const { emailEnabled, registrationsEnabled, markRegistrationsClosed } =
    useAuth();
  const navigate = useNavigate();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");

  const register = useMutation({
    ...postRegisterMutation(),
    onSuccess: () => navigate("/auth/pending", { state: { email } }),
    onError: (error) => {
      if (errorCode(error) === "registrations_disabled") {
        markRegistrationsClosed();
      }
    },
  });

  return (
    <AuthCard title="auth.register_title">
      {register.error ? <Alert>{errorMessage(register.error)}</Alert> : null}
      {registrationsEnabled ? (
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            register.mutate({
              body: { email, password, language: getLang() },
            });
          }}
        >
          <EmailField id="register-email" value={email} onChange={setEmail} />
          <PasswordField
            id="register-password"
            label="auth.password"
            autoComplete="new-password"
            value={password}
            onChange={setPassword}
            hint
          />
          <Button
            type="submit"
            disabled={register.isPending}
            className="min-h-11 w-full"
          >
            {t("auth.register_submit")}
          </Button>
        </form>
      ) : (
        <p className="text-sm text-muted-foreground">
          {t(
            emailEnabled
              ? "err.registrations_disabled"
              : "err.mail_unavailable",
          )}
        </p>
      )}
      <p className="text-sm">
        {t("auth.have_account")}{" "}
        <Link className={linkClass} to="/login">
          {t("auth.login_submit")}
        </Link>
      </p>
    </AuthCard>
  );
}

export function PendingPage() {
  useLang();
  const { emailEnabled } = useAuth();
  const location = useLocation();
  const stateEmail =
    location.state && typeof location.state === "object"
      ? (location.state as { email?: string }).email
      : undefined;
  const [email, setEmail] = useState(stateEmail ?? "");
  const [sent, setSent] = useState(false);

  const resend = useMutation({
    ...postResendMutation(),
    onSuccess: () => setSent(true),
  });

  return (
    <AuthCard title="auth.pending_title">
      <p className="text-sm text-muted-foreground">{t("auth.pending_body")}</p>
      {sent ? <Notice>{t("auth.generic_message")}</Notice> : null}
      {resend.error ? <Alert>{errorMessage(resend.error)}</Alert> : null}
      {emailEnabled ? (
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            resend.mutate({ body: { email } });
          }}
        >
          <EmailField id="pending-email" value={email} onChange={setEmail} />
          <Button
            type="submit"
            variant="secondary"
            disabled={resend.isPending}
            className="min-h-11 w-full"
          >
            {t("auth.resend_submit")}
          </Button>
        </form>
      ) : null}
      <p className="text-sm">
        <Link className={linkClass} to="/login">
          {t("auth.back_to_login")}
        </Link>
      </p>
    </AuthCard>
  );
}

/** Read the token from the URL fragment and strip it from history. */
function useFragmentToken(): string | null {
  const location = useLocation();
  const [token] = useState<string | null>(() => {
    const params = new URLSearchParams(location.hash.replace(/^#/, ""));
    return params.get("token");
  });
  useEffect(() => {
    if (window.location.hash) {
      window.history.replaceState(
        null,
        "",
        `${window.location.pathname}${window.location.search}`,
      );
    }
  }, []);
  return token;
}

export function VerifyPage() {
  useLang();
  const token = useFragmentToken();
  const verify = useMutation(postVerifyMutation());

  return (
    <AuthCard title="auth.verify_title">
      {verify.isSuccess ? (
        <>
          <Notice>
            {t(
              verify.data.status === "already_registered"
                ? "auth.verify_already"
                : "auth.verify_success",
            )}
          </Notice>
          <p className="text-sm">
            <Link className={linkClass} to="/login">
              {t("auth.login_submit")}
            </Link>
          </p>
        </>
      ) : !token || verify.isError ? (
        <>
          <Alert>{t("auth.verify_invalid")}</Alert>
          <div className="flex flex-wrap gap-x-4 gap-y-2 text-sm">
            <Link className={linkClass} to="/auth/pending">
              {t("auth.request_new_link")}
            </Link>
            <Link className={linkClass} to="/login">
              {t("auth.back_to_login")}
            </Link>
          </div>
        </>
      ) : (
        <>
          <p className="text-sm text-muted-foreground">
            {t("auth.verify_body")}
          </p>
          <Button
            type="button"
            disabled={verify.isPending}
            className="min-h-11 w-full"
            onClick={() => verify.mutate({ body: { token } })}
          >
            {t("auth.verify_submit")}
          </Button>
        </>
      )}
    </AuthCard>
  );
}

export function ResetPage() {
  useLang();
  const token = useFragmentToken();
  const [password, setPassword] = useState("");
  const confirm = useMutation(postPasswordResetConfirmMutation());
  const invalid =
    !token || (confirm.isError && errorCode(confirm.error) === "invalid_link");

  return (
    <AuthCard title="auth.reset_confirm_title">
      {confirm.isSuccess ? (
        <>
          <Notice>{t("auth.reset_success")}</Notice>
          <p className="text-sm">
            <Link className={linkClass} to="/login">
              {t("auth.login_submit")}
            </Link>
          </p>
        </>
      ) : invalid ? (
        <>
          <Alert>{t("auth.reset_invalid")}</Alert>
          <p className="text-sm">
            <Link className={linkClass} to="/login">
              {t("auth.back_to_login")}
            </Link>
          </p>
        </>
      ) : (
        <>
          {confirm.error ? <Alert>{errorMessage(confirm.error)}</Alert> : null}
          <form
            className="space-y-4"
            onSubmit={(event) => {
              event.preventDefault();
              if (token) confirm.mutate({ body: { token, password } });
            }}
          >
            <PasswordField
              id="reset-password"
              label="auth.new_password"
              autoComplete="new-password"
              value={password}
              onChange={setPassword}
              hint
            />
            <Button
              type="submit"
              disabled={confirm.isPending}
              className="min-h-11 w-full"
            >
              {t("auth.reset_submit_new")}
            </Button>
          </form>
        </>
      )}
    </AuthCard>
  );
}

export function SetupPage() {
  useLang();
  const { me } = useAuth();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const save = useMutation({
    ...putProfileInstrumentsMutation(),
    onSuccess: (data) => {
      queryClient.setQueryData(getMeQueryKey(), data);
      navigate("/");
    },
    onError: toastFailure,
  });

  return (
    <AuthCard title="auth.setup_title">
      <p className="text-sm text-muted-foreground">{t("auth.setup_body")}</p>
      {save.error ? <Alert>{errorMessage(save.error)}</Alert> : null}
      <InstrumentSelector
        key={(me?.instruments ?? []).map((i) => i.id).join(",")}
        initial={(me?.instruments ?? []).map((i) => i.id)}
        pending={save.isPending}
        submitLabel={t("auth.setup_submit")}
        onSave={(instrumentIds) =>
          save.mutate({ body: { instrument_ids: instrumentIds } })
        }
      />
    </AuthCard>
  );
}
