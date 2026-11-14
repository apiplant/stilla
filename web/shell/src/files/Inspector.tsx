// The inspector (doc 05): details of the selected file or folder, and its
// history — restore, label, pin, compare (doc 16).

import { For, Show, createSignal, onSettled, untrack } from "solid-js";
import type { FileMeta, Version } from "@stilla/sdk";
import { Button, ConfirmDialog, Icon, PromptDialog, Spinner, toast } from "@stilla/ui";
import { formatSize, formatTime, nameOf, parentOf } from "../format";
import { fileHref, navigate } from "../router";
import { useSession } from "../session";
import { CompareDialog } from "./Compare";
import { iconFor } from "./icons";

export type InspectorTab = "details" | "history";

const SOURCES: Record<string, string> = {
  web: "Saved",
  upload: "Uploaded",
  restore: "Restored",
  external: "Changed outside Stilla",
  plugin: "Saved by a plugin",
};

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function Inspector(props: { path: string; tab: InspectorTab; onTab: (t: InspectorTab) => void; onClose: () => void }) {
  return (
    <aside class="inspector" aria-label="Inspector">
      <header>
        <div class="segmented" role="tablist">
          <button class={{ on: props.tab === "details" }} onClick={() => props.onTab("details")}>
            Details
          </button>
          <button class={{ on: props.tab === "history" }} onClick={() => props.onTab("history")}>
            History
          </button>
        </div>
        <Button icon="x" variant="ghost" title="Close" onClick={props.onClose} />
      </header>
      <Show when={props.tab === "details"} fallback={<History path={props.path} />}>
        <Details path={props.path} />
      </Show>
    </aside>
  );
}

function Details(props: { path: string }) {
  const session = useSession();
  const [meta, setMeta] = createSignal<FileMeta | undefined>();
  const [error, setError] = createSignal("");
  const load = () =>
    session.client.stat(untrack(() => props.path)).then(setMeta, (e) => setError(message(e)));
  onSettled(() => {
    void load();
    return session.client.events(() => void load(), { path: untrack(() => props.path) });
  });
  const toggleStar = async () => {
    const m = meta();
    if (!m) return;
    await session.client.star(m.path, !m.starred);
    await load();
  };
  return (
    <Show when={!error()} fallback={<p class="muted pad">{error()}</p>}>
      <Show when={meta()} fallback={<div class="center"><Spinner /></div>}>
        {(m) => (
          <div class="details">
            <div class="details-art">
              <Show
                when={m().kind === "file" && (/^(image|video)\//.test(m().mime) || m().mime === "application/pdf")}
                fallback={<Icon name={iconFor(m())} size={56} class={m().kind === "dir" ? "icon-folder" : "icon-file"} />}
              >
                <img alt="" src={session.client.thumbUrl(m(), 512)} onError={(e) => (e.currentTarget.style.display = "none")} />
              </Show>
            </div>
            <h3 class="details-name">{m().name || "Home"}</h3>
            <dl>
              <dt>Kind</dt>
              <dd>{m().kind === "dir" ? "Folder" : m().mime}</dd>
              <Show when={m().kind === "file"}>
                <dt>Size</dt>
                <dd>{formatSize(m().size)}</dd>
              </Show>
              <dt>Modified</dt>
              <dd>{formatTime(m().mtime)}</dd>
              <dt>Location</dt>
              <dd>
                <a
                  href={fileHref(parentOf(m().path))}
                  onClick={(e) => {
                    e.preventDefault();
                    navigate(fileHref(parentOf(m().path)));
                  }}
                >
                  {parentOf(m().path) === "/" ? "Home" : nameOf(parentOf(m().path))}
                </a>
              </dd>
              <Show when={m().host_path}>
                {(hp) => (
                  <>
                    <dt>On disk</dt>
                    <dd class="details-hostpath" title={hp()}>
                      <code>{hp()}</code>
                    </dd>
                  </>
                )}
              </Show>
            </dl>
            <div class="details-actions">
              <Button icon="star" onClick={() => void toggleStar()}>
                {m().starred ? "Unstar" : "Star"}
              </Button>
              <Show when={m().kind === "file"}>
                <Button icon="download" onClick={() => (window.location.href = session.client.rawUrl(m().path, true))}>
                  Download
                </Button>
              </Show>
            </div>
          </div>
        )}
      </Show>
    </Show>
  );
}

function History(props: { path: string }) {
  const session = useSession();
  const client = session.client;
  const [versions, setVersions] = createSignal<Version[] | undefined>();
  const [error, setError] = createSignal("");
  const [confirm, setConfirm] = createSignal<Version | undefined>();
  const [labelling, setLabelling] = createSignal<Version | undefined>();
  const [compare, setCompare] = createSignal<{ older: Version; newer: Version } | undefined>();

  const load = async () => {
    try {
      setVersions((await client.versions(untrack(() => props.path))).versions);
    } catch (e) {
      setError(message(e));
    }
  };
  onSettled(() => {
    void load();
    return client.events(
      (e) => {
        if ("path" in e && e.path === untrack(() => props.path)) void load();
      },
      { path: untrack(() => props.path) },
    );
  });

  const restore = async (v: Version) => {
    try {
      await client.restore(v.id);
      toast(`Restored version ${v.seq}`);
      await load();
    } catch (e) {
      toast(`Restore: ${message(e)}`, { error: true });
    }
  };
  const setMeta = async (v: Version, meta: { label?: string; pinned?: boolean }) => {
    try {
      await client.versionMeta(v.id, meta);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };

  return (
    <div class="history">
      <Show when={!error()} fallback={<p class="muted pad">{error()}</p>}>
        <Show when={versions()} fallback={<div class="center"><Spinner /></div>}>
          {(list) => (
            <Show when={list().length} fallback={<p class="muted pad">No versions yet. Saving the file creates one.</p>}>
              <ol class="versions">
                <For each={list()}>
                  {(v, i) => (
                    <li>
                      <div class="version-line">
                        <strong>{v.label ?? `Version ${v.seq}`}</strong>
                        <Show when={i() === 0}>
                          <span class="badge">Current</span>
                        </Show>
                        <Show when={v.pinned}>
                          <span class="badge" title="Kept forever">
                            <Icon name="pin" size={11} /> Pinned
                          </span>
                        </Show>
                      </div>
                      <div class="muted">
                        <Show when={v.label}>Version {v.seq} · </Show>
                        {SOURCES[v.source] ?? v.source} · {formatTime(Date.parse(v.created_at))} · {formatSize(v.size)}
                      </div>
                      <div class="version-actions">
                        <Button icon="download" variant="ghost" title="Download" onClick={() => (window.location.href = client.versionRawUrl(v.id))} />
                        <Show when={list()[i() + 1]}>
                          {(previous) => (
                            <Button icon="compare" variant="ghost" title="Compare with the version before" onClick={() => setCompare({ older: previous(), newer: v })} />
                          )}
                        </Show>
                        <Button icon="tag" variant="ghost" title="Name this version" onClick={() => setLabelling(v)} />
                        <Button
                          icon="pin"
                          variant="ghost"
                          title={v.pinned ? "Unpin (retention may remove it)" : "Pin (keep forever)"}
                          onClick={() => void setMeta(v, { pinned: !v.pinned })}
                        />
                        <Show when={i() > 0}>
                          <Button icon="restore" variant="ghost" onClick={() => setConfirm(v)}>
                            Restore
                          </Button>
                        </Show>
                      </div>
                    </li>
                  )}
                </For>
              </ol>
            </Show>
          )}
        </Show>
      </Show>
      <Show when={confirm()}>
        {(v) => (
          <ConfirmDialog
            title={`Restore version ${v().seq}?`}
            message="The current content stays in the history as its own version."
            confirm="Restore"
            onConfirm={() => void restore(v())}
            onClose={() => setConfirm(undefined)}
          />
        )}
      </Show>
      <Show when={labelling()}>
        {(v) => (
          <PromptDialog
            title="Name this version"
            initial={v().label ?? ""}
            confirm="Save"
            allowEmpty
            onSubmit={(label) => void setMeta(v(), { label, pinned: label ? true : v().pinned })}
            onClose={() => setLabelling(undefined)}
          />
        )}
      </Show>
      <Show when={compare()}>{(c) => <CompareDialog older={c().older} newer={c().newer} onClose={() => setCompare(undefined)} />}</Show>
    </div>
  );
}
