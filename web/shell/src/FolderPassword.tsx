import { Show, createSignal, onSettled } from "solid-js";
import { Button, Icon, toast } from "@stilla/ui";
import { useSession } from "./session";

const bytes = (value: string) => new TextEncoder().encode(value).length;

function weakPassword(value: string) {
  const normalized = value.trim().toLowerCase();
  const obvious = /^(.)\1+$/.test(normalized)
    || /^(password|letmein|qwerty|welcome|admin|12345|123456|iloveyou)/.test(normalized)
    || /^(?:0123|1234|2345|3456|4567|5678|6789)+$/.test(normalized);
  return value.length < 10 || obvious;
}

export function UnlockFolder(props: { path: string; onUnlocked: () => void; onCancel: () => void }) {
  const session = useSession();
  const [password, setPassword] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  let dialog!: HTMLDialogElement;
  let succeeded = false;
  onSettled(() => { if (!dialog.open) dialog.showModal(); });

  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await session.client.post("/api/folder-password/unlock", { path: props.path, password: password() });
      succeeded = true;
      dialog.close();
      setPassword("");
      props.onUnlocked();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return <dialog class="ui-dialog folder-unlock-dialog" ref={dialog} aria-labelledby="folder-unlock-title"
    onClose={() => { if (!succeeded) props.onCancel(); }}>
    <form class="folder-unlock" onSubmit={submit}>
      <div class="folder-unlock-icon"><Icon name="lock" size={23} /></div>
      <div class="folder-unlock-heading">
        <span class="folder-unlock-eyebrow">Protected folder</span>
        <h2 id="folder-unlock-title">Unlock to continue</h2>
        <p>Enter the password to open this folder and its contents.</p>
      </div>
      <div class="folder-unlock-location"><Icon name="folder" size={17} /><span title={props.path}>{props.path}</span></div>
      <label class="folder-unlock-field">Folder password
        <input class="ui-input" type="password" required autocomplete="current-password" autofocus
          value={password()} onInput={(event) => { setPassword(event.currentTarget.value); setError(""); }} />
      </label>
      <Show when={error()}><p class="folder-unlock-error" role="alert"><Icon name="info" size={16} />{error()}</p></Show>
      <div class="folder-unlock-actions">
        <Button type="button" disabled={busy()} onClick={() => dialog.close()}>Back to files</Button>
        <Button type="submit" variant="primary" disabled={busy() || !password()}>{busy() ? "Unlocking…" : "Unlock folder"}</Button>
      </div>
    </form>
  </dialog>;
}

export function FolderPasswordButton(props: { path: string; onSaved?: () => void }) {
  const [open, setOpen] = createSignal(false);
  return <>
    <Button type="button" onClick={() => setOpen(true)}>Folder password</Button>
    <Show when={open()}>{(opened) => <FolderPasswordDialog path={props.path} onSaved={props.onSaved} onClose={() => setOpen(false)} />}</Show>
  </>;
}

export function FolderPasswordDialog(props: { path: string; onSaved?: () => void; onClose?: () => void }) {
  const session = useSession();
  const [password, setPassword] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const weak = () => password().length > 0 && weakPassword(password());
  const tooLong = () => bytes(password()) > 256;
  let dialog!: HTMLDialogElement;
  const save = async (value: string | null) => {
    setBusy(true);
    try {
      await session.client.json("/api/folder-password", {
        method: "PUT", headers: { "content-type": "application/json" },
        body: JSON.stringify({ path: props.path, password: value }),
      });
      dialog.close();
      toast(value === null ? "Folder password removed" : "Folder password saved");
      props.onSaved?.();
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), { error: true });
    } finally { setBusy(false); }
  };
  onSettled(() => { if (!dialog.open) dialog.showModal(); });
  return <dialog class="ui-dialog folder-password-dialog" ref={dialog} aria-labelledby="folder-password-title" onClose={() => props.onClose?.()}>
      <form class="folder-password-form" onSubmit={(event) => { event.preventDefault(); if (password() && !tooLong()) void save(password()); }}>
        <div class="folder-password-heading">
          <span class="folder-unlock-icon"><Icon name="lock" size={21} /></span>
          <div><span class="folder-unlock-eyebrow">Folder security</span><h2 id="folder-password-title">Set a folder password</h2></div>
        </div>
        <p class="folder-password-path">{props.path}</p>
        <label class="folder-unlock-field">New password
          <input class="ui-input" type="password" autocomplete="new-password" maxlength={256} value={password()}
            aria-describedby="folder-password-strength"
            onInput={(event) => setPassword(event.currentTarget.value)} />
        </label>
      <Show when={password().length > 0}>
          <div id="folder-password-strength" class={"folder-password-strength " + (weak() ? "is-weak" : "is-good")} role="status">
            <span class="folder-strength-mark"><Icon name={weak() ? "info" : "check"} size={15} /></span>
            <span><strong>{weak() ? "Easy to guess" : "Looks harder to guess"}</strong>
              <small>{weak() ? "A longer passphrase is safer. You can still use this password." : "Long, unique passphrases are easiest to remember."}</small></span>
          </div>
        </Show>
        <Show when={tooLong()}><p class="folder-unlock-error" role="alert">Password is over the 256 byte limit.</p></Show>
        <div class="folder-password-actions">
          <Button type="button" disabled={busy()} onClick={() => dialog.close()}>Cancel</Button>
          <Button type="button" variant="danger" disabled={busy()} onClick={() => void save(null)}>Remove password</Button>
          <Button type="submit" variant="primary" disabled={busy() || !password() || tooLong()}>{busy() ? "Saving…" : "Save password"}</Button>
        </div>
      </form>
    </dialog>;
}
