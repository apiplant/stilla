// The media plugin's UI (doc 19, doc 06).
import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { applyMediaTheme } from "./appearance";
import { FilePlayer } from "./FilePlayer";
import { FileBookReader } from "./BookReader";
import { LibraryApp } from "./Library";
import { StreamingApp } from "./Streaming";
import streamingCss from "./streaming.css?inline";
import css from "./style.css?inline";
import ebookCss from "./ebook.css?inline";

applyMediaTheme();
useCss("stilla-media-css", css);
useCss("stilla-ebook-css", ebookCss);

useCss("stilla-media-streaming-css", streamingCss);

const plugin: UiPlugin = { id: "media", workspaceApps: { "media.streaming": StreamingApp }, apps: { "media.library": LibraryApp, "media.player": FilePlayer, "media.ebook": FileBookReader } };
export default plugin;
