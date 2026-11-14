-- Options for a service besides its API key (doc 19). yt-dlp keeps its
-- cookies file or browser here, so a site that asks for a sign-in can be
-- used with an authenticated request. Never sent to browsers as a secret:
-- the cookie contents stay on the server.
ALTER TABLE p_service_settings
    ADD COLUMN config jsonb NOT NULL DEFAULT '{}'::jsonb;
