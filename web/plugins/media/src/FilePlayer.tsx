// One video or audio file opened from the file manager, in our own player
// (doc 19 "Own player UI"): played directly, and through HLS when the
// browser cannot (an .avi, an .mkv, a .wma…). Subtitles next to it, audio
// streams inside it and lyrics for songs work as in a media directory.

import type { AppProps } from "@stilla/sdk";
import { MiniPlayer, VideoPlayer } from "./Player";
import type { Item } from "./api";

export function FilePlayer(props: AppProps) {
  const audio = props.meta.mime.startsWith("audio/");
  const name = props.meta.name;
  const stem = name.replace(/\.[^.]+$/, "");
  // "Artist - Title" is the usual way songs are named.
  const [artist, title] = stem.includes(" - ") ? [stem.split(" - ")[0]!.trim(), stem.split(" - ").slice(1).join(" - ").trim()] : [undefined, stem];
  const item: Item = { id: props.path, kind: audio ? "track" : "video", title: audio ? title : stem, sort: stem, file: props.path, added: 0, artist };
  return (
    <div class={["md-file-player", { audio }]}>
      {audio ? (
        <MiniPlayer sdk={props.sdk} library="" queue={[item]} start={0} album={() => undefined} onClose={() => {}} />
      ) : (
        <VideoPlayer sdk={props.sdk} library="" queue={[item]} start={0} inline onClose={() => {}} />
      )}
    </div>
  );
}
