// Comparing two versions of a file (doc 16): a line diff for text, a
// slider for images, sizes for anything else.

import { For, Loading, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { Version } from "@stilla/sdk";
import { Dialog, Spinner } from "@stilla/ui";
import { diffLines, hunks } from "../diff";
import { formatSize, formatTime } from "../format";
import { isTextMime } from "../preview";
import { useSession } from "../session";

export function CompareDialog(props: { older: Version; newer: Version; onClose: () => void }) {
  const session = useSession();
  const text = isTextMime(props.newer.mime) && props.newer.size < 2_000_000 && props.older.size < 2_000_000;
  const image = props.newer.mime.startsWith("image/");
  const title = `Version ${props.older.seq} → ${props.newer.seq}`;
  return (
    <Dialog title={title} onClose={props.onClose} wide>
      <p class="muted small">
        {formatTime(Date.parse(props.older.created_at))} · {formatSize(props.older.size)} → {formatTime(Date.parse(props.newer.created_at))} ·{" "}
        {formatSize(props.newer.size)}
      </p>
      <Switch fallback={<p class="muted">These versions are not text or images; download them to compare.</p>}>
        <Match when={text}>
          <TextDiff older={props.older} newer={props.newer} />
        </Match>
        <Match when={image}>
          <ImageSlider before={session.client.versionRawUrl(props.older.id)} after={session.client.versionRawUrl(props.newer.id)} />
        </Match>
      </Switch>
    </Dialog>
  );
}

function TextDiff(props: { older: Version; newer: Version }) {
  const session = useSession();
  const diff = createMemo(async () => {
    const [a, b] = await Promise.all([session.client.versionText(props.older.id), session.client.versionText(props.newer.id)]);
    const name = props.newer.path.split("/").pop() ?? "";
    const changes = await session.client.structuralDiff(name, a, b).catch(() => null);
    const lines = diffLines(a, b);
    return { changes, lines: lines ? { rows: hunks(lines), added: lines.filter((l) => l.op === "add").length, removed: lines.filter((l) => l.op === "del").length } : null };
  });
  const [showLines, setShowLines] = createSignal(false);
  return (
    <Loading fallback={<div class="center"><Spinner /></div>}>
      <Show when={diff().changes}>
        {(changes) => (
          <div class="changes">
            <Show when={changes().length} fallback={<p class="muted">No changes to its content.</p>}>
              <For each={changes()}>
                {(c) => (
                  <div class={["change", c.op]}>
                    <span class="change-op">{c.op}</span>
                    <span class="change-key">{c.key}</span>
                    <span class="change-title">{c.title}</span>
                    <Show when={(c.details ?? []).length}>
                      <ul class="change-details">
                        <For each={c.details ?? []}>{(d) => <li>{d}</li>}</For>
                      </ul>
                    </Show>
                  </div>
                )}
              </For>
            </Show>
            <button type="button" class="link-button" onClick={() => setShowLines(!showLines())}>
              {showLines() ? "Hide" : "Show"} the line-by-line diff
            </button>
          </div>
        )}
      </Show>
      <Show when={!diff().changes || showLines()}>
      <Show when={diff().lines} fallback={<p class="muted">Too different to show line by line.</p>}>
        {(d) => (
          <>
            <p class="small">
              <span class="diff-add-count">+{d().added}</span> <span class="diff-del-count">−{d().removed}</span>
            </p>
            <div class="diff">
              <For each={d().rows}>
                {(row) =>
                  row.op === "fold" ? (
                    <div class="diff-fold">⋯ {row.count} unchanged lines</div>
                  ) : (
                    <div class={["diff-line", row.op]}>
                      <span class="diff-no">{row.a ?? ""}</span>
                      <span class="diff-no">{row.b ?? ""}</span>
                      <span class="diff-op">{row.op === "add" ? "+" : row.op === "del" ? "−" : " "}</span>
                      <span class="diff-text">{row.text || " "}</span>
                    </div>
                  )
                }
              </For>
            </div>
          </>
        )}
      </Show>
      </Show>
    </Loading>
  );
}

function ImageSlider(props: { before: string; after: string }) {
  const [at, setAt] = createSignal(50);
  return (
    <div class="slider-wrap">
      <div class="slider">
        <img src={props.before} alt="Older version" />
        <img src={props.after} alt="Newer version" class="slider-top" style={{ "clip-path": `inset(0 0 0 ${at()}%)` }} />
        <div class="slider-bar" style={{ left: `${at()}%` }} />
      </div>
      <input type="range" min="0" max="100" value={at()} onInput={(e) => setAt(Number(e.currentTarget.value))} aria-label="Compare" />
    </div>
  );
}
