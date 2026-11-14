import type { FileMeta } from "@stilla/sdk";
import type { IconName } from "@stilla/ui";

export function iconFor(meta: Pick<FileMeta, "kind" | "mime" | "name">): IconName {
  if (meta.mime === "inode/x-git-repo") return "git";
  if (meta.mime === "inode/x-stilla-automation") return "sparkle";
  if (meta.mime === "inode/x-stilla-media") return "video";
  if (meta.mime === "inode/x-stilla-mount") return "cloud";
  if (meta.kind === "dir") return "folder";
  if (meta.mime.startsWith("image/")) return "image";
  if (meta.mime.startsWith("video/")) return "video";
  if (meta.mime.startsWith("audio/")) return "music";
  if (meta.mime === "application/pdf") return "text";
  if (meta.mime.startsWith("text/") || /json|yaml|xml|toml|vnd\.stilla/.test(meta.mime)) return "text";
  return "file";
}
