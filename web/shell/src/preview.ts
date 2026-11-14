export const isTextMime = (mime: string) =>
  mime.startsWith("text/") || /json|yaml|xml|javascript|toml|vnd\.stilla/.test(mime) || mime === "application/x-sh";
