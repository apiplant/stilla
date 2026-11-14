import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { fileHref, navigate } from "../router";
import { useSession } from "../session";
import "./git-card-links.css";

type SearchHit = { path: string; mime: string; kind: string };
type BoardCard = { id: string; title: string };
type KanbanBoard = { key: string; title: string; cards: BoardCard[]; archive?: BoardCard[] };
type ResolvedCard = { key: string; title: string; board: string; href: string };

function issueKeys(text: string): string[] {
  return [...new Set(text.match(/\b[A-Z][A-Z0-9]{0,9}-[1-9][0-9]*\b/g) ?? [])].slice(0, 12);
}

function boardPath(path: string) {
  if (path.endsWith("/board.yaml")) {
    const parent = path.slice(0, -"/board.yaml".length);
    return parent.toLowerCase().endsWith(".kanban") ? parent : undefined;
  }
  return path.toLowerCase().endsWith(".kanban") ? path : undefined;
}

async function resolveCard(
  session: ReturnType<typeof useSession>,
  key: string,
  signal: AbortSignal,
): Promise<ResolvedCard[]> {
  const results = await session.client.json<{ hits: SearchHit[] }>(
    `/api/search?q=${encodeURIComponent(key)}&limit=20`, { signal },
  );
  const candidates = [...new Set(results.hits.map((hit) => boardPath(hit.path)).filter((path): path is string => !!path))];
  const found = await Promise.all(candidates.map(async (path) => {
    try {
      const query = new URLSearchParams({ path });
      const { board } = await session.client.json<{ board: KanbanBoard }>(`/p/kanban/board?${query}`, { signal });
      const card = [...board.cards, ...(board.archive ?? [])].find((entry) => entry.id.toUpperCase() === key);
      if (!card) return undefined;
      const params = new URLSearchParams({ card: card.id });
      if (session.workspace()?.id) params.set("ws", session.workspace()!.id);
      return {
        key,
        title: card.title,
        board: board.title || path.split("/").at(-1) || path,
        href: `${fileHref(path)}?${params}`,
      } satisfies ResolvedCard;
    } catch {
      return undefined;
    }
  }));
  return found.filter((entry): entry is ResolvedCard => !!entry);
}

/** Git commit and pull request text references become direct card links. */
export function GitCardLinks(props: { text: string }) {
  const session = useSession();
  const [cards, setCards] = createSignal<ResolvedCard[]>([]);
  const [loading, setLoading] = createSignal(false);
  let current: AbortController | undefined;

  createEffect(() => issueKeys(props.text), (keys) => {
    current?.abort();
    setCards([]);
    if (!keys.length) { setLoading(false); return; }
    const abort = new AbortController();
    current = abort;
    setLoading(true);
    void Promise.all(keys.map((key) => resolveCard(session, key, abort.signal)))
      .then((results) => { if (!abort.signal.aborted) setCards(results.flat()); })
      .catch(() => {})
      .finally(() => { if (!abort.signal.aborted) setLoading(false); });
  });

  onCleanup(() => current?.abort());

  return <Show when={cards().length || loading()}>
    <div class="git-card-links" aria-label="Linked Kanban cards">
      <div class="git-card-links-heading"><span>ISSUE REFERENCES</span><Show when={loading()}><i class="git-card-links-loading" /></Show></div>
      <Show when={cards().length} fallback={<p>Resolving issue references…</p>}>
        <div class="git-card-links-list"><For each={cards()}>{(card) => <a href={card.href} title={`${card.key} · ${card.title} · ${card.board}`} onClick={(event) => {
          if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
          event.preventDefault();
          navigate(card.href);
        }}>
          <span class="git-card-links-key">{card.key}</span><span class="git-card-links-title">{card.title}</span><small>{card.board}</small><span aria-hidden="true">↗</span>
        </a>}</For></div>
      </Show>
    </div>
  </Show>;
}
