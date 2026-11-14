-- Media collections (doc 19): hand-picked sets of items across media
-- directories. A `playlist` holds songs and clips in order, a `collection`
-- films and shows, an `album` photos and videos. Items are references
-- (library path + item id), so one item can be in many.
CREATE TABLE p_media_collections (
    id          uuid        PRIMARY KEY,
    org         uuid        NOT NULL,
    owner       uuid        NOT NULL,
    name        text        NOT NULL,
    kind        text        NOT NULL CHECK (kind IN ('playlist', 'collection', 'album')),
    shared      boolean     NOT NULL DEFAULT true,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX p_media_collections_org ON p_media_collections (org);

CREATE TABLE p_media_collection_items (
    collection  uuid        NOT NULL REFERENCES p_media_collections (id) ON DELETE CASCADE,
    position    integer     NOT NULL,
    library     text        NOT NULL,
    item        text        NOT NULL,
    added_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (collection, library, item)
);
