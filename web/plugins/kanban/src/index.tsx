// The kanban plugin's UI (doc 08). Solid and the SDK come from the shell.
import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { BoardApp } from "./Board";
import css from "./style.css?inline";

useCss("stilla-kanban-css", css);

const plugin: UiPlugin = {
  id: "kanban",
  apps: { "kanban.board": BoardApp },
};

export default plugin;
