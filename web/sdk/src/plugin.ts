// The contract between the shell and a plugin's UI module (doc 03).

import { createEffect } from "solid-js";
import type { Client } from "./client";
import type { FileMeta } from "./types";

/** What an app receives. */
export interface AppProps {
  path: string;
  meta: FileMeta;
  sdk: Sdk;
  mode: "view" | "edit";
  /** For an immersive app (it takes the whole window): back to the plain
   * file view of the same folder or file. */
  leave?: () => void;
}

/** An app is any function from props to a DOM node (or Solid JSX). */
export type AppComponent = (props: AppProps) => unknown;

/** The default export of `/plugins/<id>/ui/index.js`. */
export interface UiPlugin {
  id: string;
  /** Keyed by handler id, e.g. `kanban.board`. */
  apps?: Record<string, AppComponent>;
  /** Apps that operate on a workspace without a file. */
  workspaceApps?: Record<string, (props: { sdk: Sdk }) => unknown>;
}

/** Scoped helpers handed to an app. */
export interface Sdk {
  client: Client;
  /** `fetch` with the session and the workspace. */
  fetch(url: string, init?: RequestInit): Promise<Response>;
  file(path: string): {
    text(): Promise<string>;
    write(body: BodyInit, ifMatch?: string): Promise<FileMeta>;
  };
  /** Go to a shell URL: a file opens at `/f/<path>` (segments URL-encoded). */
  navigate(url: string): void;
  /** `createEffect(compute, apply)` for apps written without JSX; `apply`'s
   * return value is ignored. */
  effect<T>(compute: () => T, apply: (value: T) => void): void;
}

export function makeSdk(client: Client, navigate: (path: string) => void): Sdk {
  return {
    client,
    fetch: (url, init) => client.fetch(url, init),
    file: (path) => ({
      text: async () => (await client.read(path)).text(),
      write: (body, ifMatch) => client.write(path, body, { ifMatch }),
    }),
    navigate,
    // Solid treats what an effect returns as its cleanup; an arrow like
    // `(t) => (el.textContent = t)` returns a string, so drop it.
    effect: (compute, apply) =>
      createEffect(compute, (value) => {
        apply(value);
      }),
  };
}
