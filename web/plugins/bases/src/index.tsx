import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { BaseApp } from "./BaseApp";
import css from "./style.css?inline";

useCss("stilla-bases-css", css);

const plugin: UiPlugin = {
  id: "bases",
  apps: { "bases.base": BaseApp },
};

export default plugin;
