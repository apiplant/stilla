// "Download" for a media file: the original bytes, named by the browser as
// the file on disk is. One component so video, audio and photos use the same
// link everywhere (details, lists, player).

import { Show } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import { Icon } from "./Icon";
import type { Item } from "./api";

export function DownloadLink(p: {
  sdk: Sdk;
  item: Pick<Item, "file" | "title">;
  /** Button styling; the compact icon buttons use `mc-icon-btn md-nav`. */
  class?: string;
  /** Text next to the icon, when there is room for it. */
  label?: string;
  compact?: boolean;
}) {
  const what = () => p.item.title || "this file";
  return (
    <Show when={p.item.file}>
      <a
        class={p.class ?? "md-btn md-nav"}
        href={p.sdk.client.rawUrl(p.item.file!, true)}
        download
        title={`Download “${what()}”`}
        aria-label={`Download ${what()}`}
      >
        <Icon name="download" size={p.compact ? 16 : 18} />
        <Show when={p.label}>
          {" "}
          {p.label}
        </Show>
      </a>
    </Show>
  );
}
