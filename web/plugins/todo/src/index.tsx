// The todo plugin's UI (doc 08).
import type { UiPlugin } from "@stilla/sdk";
import { useCss } from "../../shared/live";
import { TodoApp } from "./TodoApp";
import css from "./style.css?inline";

useCss("stilla-todo-css", css);

const plugin: UiPlugin = { id: "todo", apps: { "todo.list": TodoApp } };
export default plugin;
