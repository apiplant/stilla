import { For, Show, createSignal, onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";
import { Portal } from "@solidjs/web";
import { Icon, type IconName } from "./icons";

export function Button(props: {
  children?: JSX.Element;
  class?: string;
  icon?: IconName;
  variant?: "primary" | "danger" | "ghost";
  title?: string;
  disabled?: boolean;
  type?: "button" | "submit";
  onClick?: (e: MouseEvent) => void;
}) {
  return (
    <button
      type={props.type ?? "button"}
      class={["ui-button", props.variant, props.class, { icon: !props.children }]}
      title={props.title}
      aria-label={props.title}
      disabled={props.disabled}
      onClick={(e) => props.onClick?.(e)}
    >
      <Show when={props.icon}>{(name) => <Icon name={name()} />}</Show>
      {props.children}
    </button>
  );
}

export function Spinner() {
  return <div class="ui-spinner" role="status" aria-label="Loading" />;
}

export function EmptyState(props: { icon: IconName; title: string; children?: JSX.Element }) {
  return (
    <div class="ui-empty">
      <Icon name={props.icon} size={40} />
      <strong>{props.title}</strong>
      {props.children}
    </div>
  );
}

export interface MenuItem {
  label: string;
  icon?: IconName;
  danger?: boolean;
  onSelect: () => void;
}
export type MenuEntry = MenuItem | "separator";

/** A context menu at a point. Closes on outside click, Escape, or a choice. */
export function Menu(props: { x: number; y: number; items: MenuEntry[]; onClose: () => void }) {
  let el: HTMLDivElement | undefined;
  onSettled(() => {
    const away = (e: Event) => {
      if (el && !el.contains(e.target as Node)) props.onClose();
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", key);
    window.addEventListener("blur", props.onClose);
    // Keep the menu on screen.
    if (el) {
      const r = el.getBoundingClientRect();
      if (r.right > window.innerWidth) el.style.left = `${Math.max(8, window.innerWidth - r.width - 8)}px`;
      if (r.bottom > window.innerHeight) el.style.top = `${Math.max(8, window.innerHeight - r.height - 8)}px`;
    }
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", key);
      window.removeEventListener("blur", props.onClose);
    };
  });
  return (
    <Portal mount={document.body}>
      <div ref={(e) => (el = e)} class="ui-menu" role="menu" style={{ left: `${props.x}px`, top: `${props.y}px` }}>
        <For each={props.items}>
          {(item) =>
            item === "separator" ? (
              <div class="ui-menu-sep" />
            ) : (
              <button
                class={["ui-menu-item", { danger: item.danger }]}
                role="menuitem"
                onClick={() => {
                  props.onClose();
                  item.onSelect();
                }}
              >
                <Show when={item.icon}>{(name) => <Icon name={name()} />}</Show>
                {item.label}
              </button>
            )
          }
        </For>
      </div>
    </Portal>
  );
}

export function Dialog(props: { title: string; children?: JSX.Element; wide?: boolean; onClose: () => void }) {
  onSettled(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  return (
    <Portal mount={document.body}>
      <div class="ui-backdrop" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
        <div class={["ui-dialog", { wide: props.wide }]} role="dialog" aria-modal="true" aria-label={props.title}>
          <h2>{props.title}</h2>
          {props.children}
        </div>
      </div>
    </Portal>
  );
}

/** Ask for a line of text (new folder, rename). */
export function PromptDialog(props: {
  title: string;
  initial?: string;
  confirm: string;
  /** Select the name without its extension, like a desktop rename. */
  selectStem?: boolean;
  /** Accept an empty answer (clearing a label). */
  allowEmpty?: boolean;
  onSubmit: (value: string) => void;
  onClose: () => void;
}) {
  const [value, setValue] = createSignal(props.initial ?? "");
  let input: HTMLInputElement | undefined;
  onSettled(() => {
    if (!input) return;
    input.focus();
    const dot = props.selectStem ? input.value.lastIndexOf(".") : -1;
    input.setSelectionRange(0, dot > 0 ? dot : input.value.length);
  });
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          const v = value().trim();
          if (v || props.allowEmpty) {
            props.onClose();
            props.onSubmit(v);
          }
        }}
      >
        <input
          ref={(e) => (input = e)}
          class="ui-input"
          value={value()}
          onInput={(e) => setValue(e.currentTarget.value)}
        />
        <div class="ui-actions">
          <Button onClick={props.onClose}>Cancel</Button>
          <Button type="submit" variant="primary">
            {props.confirm}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

export function ConfirmDialog(props: {
  title: string;
  message: string;
  confirm: string;
  danger?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      <p>{props.message}</p>
      <div class="ui-actions">
        <Button onClick={props.onClose}>Cancel</Button>
        <Button
          variant={props.danger ? "danger" : "primary"}
          onClick={() => {
            props.onClose();
            props.onConfirm();
          }}
        >
          {props.confirm}
        </Button>
      </div>
    </Dialog>
  );
}

// --- toasts ----------------------------------------------------------------

interface Toast {
  id: number;
  text: string;
  error: boolean;
  action?: { label: string; run: () => void | Promise<void> };
}
const [toasts, setToasts] = createSignal<Toast[]>([]);
let nextToast = 0;

/** A short message; with `action`, a button (Undo) while it shows. */
export function toast(text: string, opts: { error?: boolean; action?: Toast["action"] } = {}) {
  const id = nextToast++;
  setToasts((list) => [...list, { id, text, error: !!opts.error, action: opts.action }]);
  const ms = opts.error ? 6000 : opts.action ? 6000 : 3000;
  setTimeout(() => setToasts((list) => list.filter((t) => t.id !== id)), ms);
}

export function Toasts() {
  const dismiss = (id: number) => setToasts((list) => list.filter((t) => t.id !== id));
  return (
    <div class="ui-toasts" aria-live="polite">
      <For each={toasts()}>
        {(t) => (
          <div class={["ui-toast", { error: t.error }]}>
            <span>{t.text}</span>
            <Show when={t.action}>
              {(a) => (
                <button
                  class="ui-toast-action"
                  onClick={() => {
                    dismiss(t.id);
                    void a().run();
                  }}
                >
                  {a().label}
                </button>
              )}
            </Show>
          </div>
        )}
      </For>
    </div>
  );
}
