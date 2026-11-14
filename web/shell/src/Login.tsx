import { For, Show, createSignal, useContext } from "solid-js";
import { Button } from "@stilla/ui";
import { ServerPicker } from "./Servers";
import { SessionContext } from "./session";

export function Login() {
  const session = useContext(SessionContext);
  const [mode, setMode] = createSignal<"login" | "register">("login");
  const [email, setEmail] = createSignal("");
  const [password, setPassword] = createSignal("");
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  // Sign-in providers configured in stilla.toml (doc 12).
  const [providers, setProviders] = createSignal<{ provider: string; label: string; icon?: string; start_url: string }[]>([]);
  void fetch("/api/platform/auth/oauth", { credentials: "same-origin" })
    .then((r) => (r.ok ? r.json() : { providers: [] }))
    .then((r) => setProviders(r.providers ?? []))
    .catch(() => {});
  // The instance admin may have closed sign-up (M4.5).
  const [signup, setSignup] = createSignal(true);
  void fetch("/api/instance/signup", { credentials: "same-origin" })
    .then((r) => (r.ok ? r.json() : { open: true }))
    .then((r) => setSignup(r.open !== false))
    .catch(() => {});
  if (new URLSearchParams(window.location.search).has("error")) setError("Signing in with that account did not work. Try again, or use your email and password.");

  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      if (mode() === "login") await session.client.login(email(), password());
      else await session.client.register(email(), password());
      await session.signedIn();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <main class="login">
      <form class="login-card" onSubmit={submit}>
        <div class="brand">
          <span class="brand-mark" />
          Stilla
        </div>
        <h1>{mode() === "login" ? "Welcome back" : "Create your account"}</h1>
        <label>
          Email
          <input class="ui-input" type="email" autocomplete="email" required value={email()} onInput={(e) => setEmail(e.currentTarget.value)} />
        </label>
        <label>
          Password
          <input
            class="ui-input"
            type="password"
            autocomplete={mode() === "login" ? "current-password" : "new-password"}
            required
            minlength={mode() === "register" ? 8 : undefined}
            value={password()}
            onInput={(e) => setPassword(e.currentTarget.value)}
          />
        </label>
        <p class="login-error" role="alert">
          {error()}
        </p>
        <Button type="submit" variant="primary" disabled={busy()}>
          {mode() === "login" ? "Sign in" : "Create account"}
        </Button>
        <Show when={providers().length}>
          <div class="login-or">or</div>
          <For each={providers()}>
            {(p) => (
              <a class="ui-button login-provider" href={`${p.start_url}?return_to=${encodeURIComponent("/f/")}`}>
                <Show when={p.icon}>
                  <img src={p.icon} alt="" width="18" height="18" />
                </Show>
                Continue with {p.label}
              </a>
            )}
          </For>
        </Show>
        <Show when={signup() || mode() === "register"} fallback={<p class="muted small">New accounts are made by this server's administrator.</p>}>
          <button type="button" class="link" onClick={() => setMode(mode() === "login" ? "register" : "login")}>
            {mode() === "login" ? "No account yet? Create one" : "Have an account? Sign in"}
          </button>
        </Show>
        <ServerPicker login />
      </form>
    </main>
  );
}
