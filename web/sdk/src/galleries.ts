import { Client } from "./client";
import type { Organization } from "./types";

export interface MediaGallery {
  path: string;
  title: string;
  kind: "movies" | "tv" | "music" | "videos" | "photos" | "games" | "ebooks";
  locked: boolean;
  workspace: string;
  workspaceName: string;
}

export async function mediaGalleries(client: Client, workspaces?: readonly Organization[]) {
  const scope = workspaces ?? await client.organizations();
  const results = await Promise.allSettled(scope.map(async (workspace) => {
    const { galleries } = await new Client(workspace.id)
      .json<{ galleries: Omit<MediaGallery, "workspace" | "workspaceName">[] }>("/p/media/galleries");
    return galleries.map((gallery) => ({ ...gallery, workspace: workspace.id, workspaceName: workspace.name }));
  }));
  return {
    galleries: results.flatMap((result) => result.status === "fulfilled" ? result.value : []),
    partial: results.some((result) => result.status === "rejected"),
  };
}

export function galleryHref(gallery: Pick<MediaGallery, "path" | "workspace">) {
  const path = gallery.path.split("/").filter(Boolean).map(encodeURIComponent).join("/");
  return `/f/${path}?gallery=1&ws=${encodeURIComponent(gallery.workspace)}`;
}
