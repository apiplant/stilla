-- Florence-2 photo tagger settings (replaces the OpenAI-compatible vision endpoint).
CREATE TABLE p_media_tagger (
    org         uuid        PRIMARY KEY,
    size        text        NOT NULL DEFAULT 'base',
    enabled     boolean     NOT NULL DEFAULT true,
    updated_at  timestamptz NOT NULL DEFAULT now()
);
