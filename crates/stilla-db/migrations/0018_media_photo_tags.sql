-- What a photo shows: words a vision model wrote for it, searched with
-- Postgres full-text search. One row per photo, tags as an array so the UI
-- can show them as chips and the index can still match words inside one.
CREATE TABLE p_media_photo_tags (
    id           uuid        PRIMARY KEY,
    org          uuid        NOT NULL,
    library      text        NOT NULL,
    item         text        NOT NULL,
    tags         text[]      NOT NULL DEFAULT '{}',
    description  text        NOT NULL DEFAULT '',
    model        text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    -- Filled on write (a generated column cannot call array_to_string).
    tsv          tsvector    NOT NULL DEFAULT ''::tsvector,
    UNIQUE (org, library, item)
);

CREATE INDEX p_media_photo_tags_tsv ON p_media_photo_tags USING gin (tsv);
CREATE INDEX p_media_photo_tags_item ON p_media_photo_tags (org, library, item);

-- Which vision model to ask. One row per workspace; an empty url means "use
-- STILLA_VISION_URL, or do not tag at all".
CREATE TABLE p_media_vision (
    org         uuid        PRIMARY KEY,
    url         text        NOT NULL DEFAULT '',
    model       text        NOT NULL DEFAULT '',
    api_key     text        NOT NULL DEFAULT '',
    enabled     boolean     NOT NULL DEFAULT true,
    updated_at  timestamptz NOT NULL DEFAULT now()
);
