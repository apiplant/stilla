-- Every library's index in the database (doc 19, M4.5), next to the JSON
-- cache the media UI reads: items can be searched and filtered across
-- libraries, and extended (favourites now; faces later). Rewritten after
-- each scan.
CREATE TABLE p_media_items (
    org      uuid             NOT NULL,
    library  text             NOT NULL,
    id       text             NOT NULL,
    kind     text             NOT NULL,
    title    text             NOT NULL,
    parent   text,
    file     text,
    -- When it was taken or recorded (`YYYY-MM-DDTHH:MM:SS`), else the day.
    taken    text,
    year     integer,
    lat      double precision,
    lon      double precision,
    data     jsonb            NOT NULL,
    PRIMARY KEY (org, library, id)
);
CREATE INDEX p_media_items_kind ON p_media_items (org, kind);
CREATE INDEX p_media_items_taken ON p_media_items (org, taken);

-- A person's favourites (photos, songs, films …), per item.
CREATE TABLE p_media_favourites (
    org         uuid        NOT NULL,
    user_id     uuid        NOT NULL,
    library     text        NOT NULL,
    item        text        NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (org, user_id, library, item)
);
