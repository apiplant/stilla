// The projects plugin's UI (doc 09).
import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { ProjectApp } from "./ProjectApp";
import css from "./style.css?inline";
import docsCss from "../../docs/src/style.css?inline";

useCss("stilla-projects-css", css);
// Plots and charts attached to use cases are drawn with the documents'
// renderers and styles (skipped when the docs plugin already added them).
if (!document.getElementById("stilla-docs-css")) useCss("stilla-docs-diagrams-css", docsCss);

const plugin: UiPlugin = { id: "projects", apps: { "projects.project": ProjectApp } };
export default plugin;
