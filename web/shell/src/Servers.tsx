import { For, Show, createSignal } from "solid-js";
import { Portal } from "@solidjs/web";
import { Button, Icon } from "@stilla/ui";

import { connectServer, savedServers } from "@stilla/sdk";

export { restoreServers } from "@stilla/sdk";

export function ServerPicker(props: { login?: boolean }) {
  const current = window.location.origin;
  const [servers, setServers] = createSignal(savedServers());
  const [address, setAddress] = createSignal("");
  const [error, setError] = createSignal("");
  const [isOpen, setIsOpen] = createSignal(false);
  let dialog!: HTMLDialogElement;

  const open = () => {
    setServers(savedServers());
    setAddress("");
    setError("");
    setIsOpen(true);
  };
  const connect = (value: string) => {
    try {
      if (!connectServer(value)) dialog.close();
    } catch {
      setError("Enter a server origin, such as http://localhost:8640.");
    }
  };

  return <>
    <button type="button" class={["server-picker-trigger", { "server-picker-login": props.login }]} onClick={open}>
      <span class="server-picker-icon"><Icon name="cloud" size={17} /></span>
      <span class="server-picker-label"><strong>{props.login ? "Choose server" : "Switch server"}</strong><small title={current}>{window.location.host}</small></span>
      <Icon name="chevronDown" size={14} />
    </button>
    <Show when={isOpen()}>
      <Portal>
        <dialog ref={(element) => {
          dialog = element;
          queueMicrotask(() => { if (element.isConnected) element.showModal(); });
        }} class="ui-dialog server-dialog" aria-labelledby="server-dialog-heading" onClose={() => setIsOpen(false)} onClick={(event) => {
          if (event.target === event.currentTarget) dialog.close();
        }}>
          <div class="server-dialog-inner">
            <header class="server-dialog-header">
              <span class="server-picker-icon"><Icon name="cloud" size={21} /></span>
              <div><h2 id="server-dialog-heading">Choose a server</h2><p>Open a saved Stilla server or connect to a new one.</p></div>
              <Button type="button" icon="x" variant="ghost" title="Close server picker" onClick={() => dialog.close()} />
            </header>
            <div class="server-dialog-list" role="group" aria-label="Saved servers">
              <For each={servers()}>{(server) => <button type="button" class="server-dialog-row" aria-current={server === current ? "true" : undefined} onClick={() => connect(server)}>
                <span class="server-picker-icon"><Icon name="cloud" size={17} /></span>
                <span class="server-picker-label"><strong>{new URL(server).host}</strong><small>{server}</small></span>
                <Show when={server === current} fallback={<span class="server-dialog-open">Open</span>}>
                  <span class="server-dialog-current"><Icon name="check" size={13} /> Current</span>
                </Show>
              </button>}</For>
            </div>
            <form class="server-dialog-form" novalidate onSubmit={(event) => {
              event.preventDefault();
              event.stopPropagation();
              connect(address());
            }}>
              <label for="server-address">Server address</label>
              <div>
                <input id="server-address" class="ui-input" type="url" autocomplete="url" placeholder="http://localhost:8640"
                  value={address()} aria-invalid={error() ? "true" : undefined} aria-describedby={error() ? "server-address-error" : undefined}
                  onInput={(event) => { setAddress(event.currentTarget.value); setError(""); }} />
                <Button type="submit" variant="primary" disabled={!address().trim()}>Open server</Button>
              </div>
              <Show when={error()}><p id="server-address-error" role="alert">{error()}</p></Show>
            </form>
          </div>
        </dialog>
      </Portal>
    </Show>
  </>;
}
