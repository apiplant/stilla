import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { SheetApp } from "./SheetApp";
import css from "./style.css?inline";

useCss("stilla-sheets-css", css);

const plugin: UiPlugin = { id: "sheets", apps: { "sheets.workbook": SheetApp } };
export default plugin;
