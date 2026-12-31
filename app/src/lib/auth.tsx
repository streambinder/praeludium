import {
  type QueryClient,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useState,
} from "react";
import { useNavigate } from "react-router";

import {
  getConfigOptions,
  getConfigQueryKey,
  getMeOptions,
  getMeQueryKey,
  postLogoutMutation,
} from "@/client/@tanstack/react-query.gen";
import type { Me } from "@/client/types.gen";
import { clearUserTimers, setTimerUser } from "@/lib/timer";

export interface AuthState {
  /** True while the session state is still unknown. */
  pending: boolean;
  me: Me | null;
  /** Mail actions (register, resend, reset) may be offered. */
  emailEnabled: boolean;
  /** Create-account may be offered. */
  registrationsEnabled: boolean;
  /** Record a 403 registrations_disabled answer locally. */
  markRegistrationsClosed: () => void;
  logout: () => void;
}

const AuthContext = createContext<AuthState | null>(null);

export function useAuth(): AuthState {
  const state = useContext(AuthContext);
  if (!state) throw new Error("useAuth outside AuthProvider");
  return state;
}

export function errorCode(error: unknown): string | null {
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code?: unknown }).code;
    return typeof code === "string" ? code : null;
  }
  return null;
}

function queryId(queryKey: readonly unknown[]): string | null {
  const head = queryKey[0];
  if (head && typeof head === "object" && "_id" in head) {
    const id = (head as { _id?: unknown })._id;
    return typeof id === "string" ? id : null;
  }
  return null;
}

const AUTH_QUERY_IDS = new Set(["getMe", "getConfig"]);

/** Drop every domain query; auth queries stay as the authority. */
export function clearDomainQueries(queryClient: QueryClient): void {
  queryClient.removeQueries({
    predicate: (query) => !AUTH_QUERY_IDS.has(queryId(query.queryKey) ?? ""),
  });
}

/**
 * Global session handling: a domain 401 returns to the
 * landing page, a 403 profile_incomplete to first setup.
 * Both re-derive the state from /api/auth/me.
 */
function useSessionGuard(queryClient: QueryClient): void {
  useEffect(() => {
    const handle = (error: unknown) => {
      const code = errorCode(error);
      if (code !== "unauthorized" && code !== "profile_incomplete") return;
      const me = queryClient.getQueryData<Me>(getMeQueryKey());
      if (!me) return;
      if (code === "profile_incomplete" && !me.profile_complete) return;
      clearDomainQueries(queryClient);
      void queryClient.resetQueries({ queryKey: getMeQueryKey() });
    };
    const unsubQueries = queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "error") return;
      if (AUTH_QUERY_IDS.has(queryId(event.query.queryKey) ?? "")) return;
      handle(event.action.error);
    });
    const unsubMutations = queryClient.getMutationCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "error") return;
      handle(event.action.error);
    });
    return () => {
      unsubQueries();
      unsubMutations();
    };
  }, [queryClient]);
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  // When a 403 registrations_disabled answer latched
  // the create-account action off. The latch holds
  // against the config that was already loaded; a
  // config fetched after the latch that says
  // registrations are open clears it.
  const [registrationsClosedAt, setRegistrationsClosedAt] = useState<
    number | null
  >(null);

  const meQuery = useQuery({ ...getMeOptions(), retry: false });
  const configQuery = useQuery({ ...getConfigOptions(), retry: false });
  useSessionGuard(queryClient);

  const config = configQuery.data;
  useEffect(() => {
    if (
      registrationsClosedAt !== null &&
      config?.registrations_enabled === true &&
      configQuery.dataUpdatedAt > registrationsClosedAt
    ) {
      setRegistrationsClosedAt(null);
    }
  }, [registrationsClosedAt, config, configQuery.dataUpdatedAt]);

  const me = meQuery.data ?? null;
  setTimerUser(me?.email ?? null);

  const logoutMutation = useMutation(postLogoutMutation());
  const logout = () => {
    const email = me?.email;
    const finish = () => {
      if (email) clearUserTimers(email);
      setTimerUser(null);
      clearDomainQueries(queryClient);
      void queryClient.resetQueries({ queryKey: getMeQueryKey() });
      void queryClient.invalidateQueries({ queryKey: getConfigQueryKey() });
      navigate("/login");
    };
    // The route answers 204 always; a network failure still
    // clears the local state.
    logoutMutation.mutate({}, { onSuccess: finish, onError: finish });
  };

  // Fail closed on the mail boolean (FR-027): an error or
  // malformed answer hides the email actions.
  const emailEnabled = config?.email_auth_enabled === true;
  // Fail open on the registrations boolean: a missing
  // field shows create-account; an explicit false or a
  // 403 answer hides it.
  const registrationsEnabled =
    emailEnabled &&
    registrationsClosedAt === null &&
    config?.registrations_enabled !== false;
  const value: AuthState = {
    pending: meQuery.isPending,
    me,
    emailEnabled,
    registrationsEnabled,
    markRegistrationsClosed: () => setRegistrationsClosedAt(Date.now()),
    logout,
  };

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
