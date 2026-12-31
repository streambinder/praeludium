import { useQuery } from "@tanstack/react-query";
import {
  BookOpen,
  CalendarDays,
  Contrast,
  Library,
  LogOut,
  Moon,
  Pause,
  Play,
  Settings,
  Sun,
  Target,
} from "lucide-react";
import {
  lazy,
  Suspense,
  useEffect,
  useState,
  useSyncExternalStore,
} from "react";
import { Link, Navigate, NavLink, Route, Routes } from "react-router";

import { getSettingsOptions } from "./client/@tanstack/react-query.gen";
import { QueryState, useLang, useTheme } from "./components/shared";
import { Button } from "./components/ui/button";
import { Toaster } from "./components/ui/sonner";
import { AuthProvider, useAuth } from "./lib/auth";
import { setLang, t } from "./lib/i18n";
import { cycleTheme } from "./lib/theme";
import {
  elapsedMs,
  fmtClock,
  getActiveTimer,
  loadTimer,
  subscribeTimer,
  tickTimer,
  toggleTimer,
} from "./lib/timer";
import { cn } from "./lib/utils";

const Today = lazy(() => import("./routes/Today"));
const Pieces = lazy(() => import("./routes/Pieces"));
const Auditions = lazy(() => import("./routes/Auditions"));
const AuditionDetail = lazy(() => import("./routes/AuditionDetail"));
const Readiness = lazy(() => import("./routes/Readiness"));
const MockSetup = lazy(() => import("./routes/MockSetup"));
const MockRun = lazy(() => import("./routes/MockRun"));
const Diary = lazy(() => import("./routes/Diary"));
const DiaryDay = lazy(() => import("./routes/DiaryDay"));
const PieceDetail = lazy(() => import("./routes/PieceDetail"));
const SettingsPage = lazy(() => import("./routes/Settings"));
const LoginPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.LoginPage })),
);
const RegisterPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.RegisterPage })),
);
const PendingPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.PendingPage })),
);
const VerifyPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.VerifyPage })),
);
const ResetPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.ResetPage })),
);
const SetupPage = lazy(() =>
  import("./routes/Auth").then((m) => ({ default: m.SetupPage })),
);

const SECTIONS = [
  { to: "/", key: "nav.today", icon: CalendarDays, end: true },
  { to: "/pieces", key: "nav.pieces", icon: Library, end: false },
  { to: "/auditions", key: "nav.auditions", icon: Target, end: false },
  { to: "/diary", key: "nav.diary", icon: BookOpen, end: false },
  { to: "/settings", key: "nav.settings", icon: Settings, end: false },
] as const;

function ThemeToggle() {
  const theme = useTheme();
  useLang();
  const Icon = theme === "system" ? Contrast : theme === "light" ? Sun : Moon;
  return (
    <Button
      variant="ghost"
      size="icon"
      onClick={cycleTheme}
      aria-label={t(`theme.${theme}`)}
    >
      <Icon />
    </Button>
  );
}

function LogoutButton() {
  const { logout } = useAuth();
  useLang();
  return (
    <Button variant="ghost" size="sm" onClick={logout}>
      <LogOut />
      <span className="hidden sm:inline">{t("auth.logout")}</span>
    </Button>
  );
}

function BrandHeader({ logout }: { logout?: boolean }) {
  return (
    <header className="sticky top-0 z-30 -mx-4 border-b bg-background/85 px-4 backdrop-blur">
      <div className="mx-auto flex h-14 max-w-5xl items-center gap-3">
        <span className="flex items-center gap-2">
          <img src="/favicon.svg" alt="" className="h-8 w-8 rounded-lg" />
          <span className="font-display text-xl font-semibold">præludium</span>
        </span>
        <div className="ml-auto flex items-center gap-1">
          {logout ? <LogoutButton /> : null}
          <ThemeToggle />
        </div>
      </div>
    </header>
  );
}

function TimerBar() {
  const active = useSyncExternalStore(
    subscribeTimer,
    getActiveTimer,
    getActiveTimer,
  );
  const [, setNow] = useState(Date.now());
  useEffect(() => {
    const id = setInterval(() => {
      tickTimer();
      setNow(Date.now());
    }, 1000);
    return () => clearInterval(id);
  }, []);
  if (!active) return null;
  const state = loadTimer(active.day, active.pieceId);
  if (!state.since && state.acc === 0) return null;
  return (
    <div className="fixed inset-x-3 bottom-20 z-40 mx-auto flex max-w-xl items-center gap-3 rounded-full border bg-card px-4 py-2 shadow-lg md:bottom-6">
      <span className="min-w-0 flex-1 truncate text-sm font-medium">
        {active.title}
      </span>
      <span className="font-display text-lg tabular-nums">
        {fmtClock(elapsedMs(state))}
        {active.targetMin > 0 ? (
          <span className="text-sm text-muted-foreground">
            {" "}
            / {active.targetMin}:00
          </span>
        ) : null}
      </span>
      <Button
        size="icon"
        variant="secondary"
        aria-label={state.since ? "Pause" : "Resume"}
        onClick={() => toggleTimer(active)}
      >
        {state.since ? <Pause /> : <Play />}
      </Button>
    </div>
  );
}

function CompleteShell() {
  useLang();
  const settings = useQuery(getSettingsOptions());
  useEffect(() => {
    if (settings.data?.language) setLang(settings.data.language);
  }, [settings.data?.language]);

  return (
    <div className="mx-auto min-h-screen w-full max-w-5xl px-4 pb-28 md:pb-10">
      <header className="sticky top-0 z-30 -mx-4 border-b bg-background/85 px-4 backdrop-blur">
        <div className="mx-auto flex h-14 max-w-5xl items-center gap-3">
          <Link to="/" className="flex items-center gap-2">
            <img src="/favicon.svg" alt="" className="h-8 w-8 rounded-lg" />
            <span className="font-display text-xl font-semibold">
              præludium
            </span>
          </Link>
          <nav
            aria-label={t("nav.label")}
            className="ml-auto hidden items-center gap-1 md:flex"
          >
            {SECTIONS.map(({ to, key, end }) => (
              <NavLink
                key={to}
                to={to}
                end={end}
                className={({ isActive }) =>
                  cn(
                    "rounded-full px-3 py-1.5 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground",
                    isActive && "bg-secondary text-foreground",
                  )
                }
              >
                {t(key)}
              </NavLink>
            ))}
          </nav>
          <div className="ml-auto flex items-center gap-1 md:ml-0">
            <LogoutButton />
            <ThemeToggle />
          </div>
        </div>
      </header>

      <main className="pt-6">
        <Suspense fallback={<QueryState isPending error={null} />}>
          <Routes>
            <Route path="/" element={<Today />} />
            <Route path="/pieces" element={<Pieces />} />
            <Route path="/auditions" element={<Auditions />} />
            <Route path="/auditions/:id" element={<AuditionDetail />} />
            <Route path="/auditions/:id/readiness" element={<Readiness />} />
            <Route path="/auditions/:id/mock" element={<MockSetup />} />
            <Route path="/auditions/:id/mock/:mockId" element={<MockRun />} />
            <Route path="/diary" element={<Diary />} />
            <Route path="/diary/day/:date" element={<DiaryDay />} />
            <Route path="/diary/piece/:id" element={<PieceDetail />} />
            <Route path="/settings" element={<SettingsPage />} />
            <Route path="/login" element={<Navigate to="/" replace />} />
            <Route path="/register" element={<Navigate to="/" replace />} />
            <Route path="/setup" element={<Navigate to="/" replace />} />
            {/* Verify and reset links must work while
                logged in: the token, not the session,
                decides. Pending still redirects home. */}
            <Route path="/auth/verify" element={<VerifyPage />} />
            <Route path="/auth/reset" element={<ResetPage />} />
            <Route path="/auth/*" element={<Navigate to="/" replace />} />
            <Route path="*" element={<Today />} />
          </Routes>
        </Suspense>
      </main>

      <TimerBar />
      <Toaster richColors position="top-center" />

      <nav
        aria-label={t("nav.label")}
        className="fixed inset-x-0 bottom-0 z-30 border-t bg-background/90 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden"
      >
        <div className="grid grid-cols-5">
          {SECTIONS.map(({ to, key, icon: Icon, end }) => (
            <NavLink
              key={to}
              to={to}
              end={end}
              className={({ isActive }) =>
                cn(
                  "flex flex-col items-center gap-0.5 py-2 text-[11px] font-medium text-muted-foreground",
                  isActive && "text-primary",
                )
              }
            >
              <Icon className="h-5 w-5" />
              {t(key)}
            </NavLink>
          ))}
        </div>
      </nav>
    </div>
  );
}

function LandingShell() {
  return (
    <div className="mx-auto min-h-screen w-full max-w-5xl px-4 pb-16">
      <BrandHeader />
      <main>
        <Suspense fallback={<QueryState isPending error={null} />}>
          <Routes>
            <Route path="/" element={<LoginPage />} />
            <Route path="/login" element={<LoginPage />} />
            <Route path="/register" element={<RegisterPage />} />
            <Route path="/auth/pending" element={<PendingPage />} />
            <Route path="/auth/verify" element={<VerifyPage />} />
            <Route path="/auth/reset" element={<ResetPage />} />
            <Route path="*" element={<LoginPage />} />
          </Routes>
        </Suspense>
      </main>
      <Toaster richColors position="top-center" />
    </div>
  );
}

function SetupShell() {
  return (
    <div className="mx-auto min-h-screen w-full max-w-5xl px-4 pb-16">
      <BrandHeader logout />
      <main>
        <Suspense fallback={<QueryState isPending error={null} />}>
          <Routes>
            {/* Verify and reset links must work with an
                incomplete profile too; every other route
                stays on setup. */}
            <Route path="/auth/verify" element={<VerifyPage />} />
            <Route path="/auth/reset" element={<ResetPage />} />
            <Route path="*" element={<SetupPage />} />
          </Routes>
        </Suspense>
      </main>
      <Toaster richColors position="top-center" />
    </div>
  );
}

function Shell() {
  const { pending, me } = useAuth();
  if (pending) {
    return (
      <div className="mx-auto min-h-screen w-full max-w-5xl px-4 pb-16">
        <BrandHeader />
        <main className="pt-6">
          <QueryState isPending error={null} />
        </main>
      </div>
    );
  }
  if (!me) return <LandingShell />;
  if (!me.profile_complete) return <SetupShell />;
  return <CompleteShell />;
}

export default function App() {
  return (
    <AuthProvider>
      <Shell />
    </AuthProvider>
  );
}
