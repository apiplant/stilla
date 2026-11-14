-- Playlists belong to one media gallery. Older playlists could contain items
-- from several libraries, so split those entries into one playlist per
-- library before assigning each playlist its gallery.
ALTER TABLE p_media_collections ADD COLUMN gallery text;

CREATE TEMP TABLE p_media_collection_gallery_split ON COMMIT DROP AS
WITH first_library AS (
    SELECT DISTINCT ON (collection) collection, library
    FROM p_media_collection_items
    ORDER BY collection, position, added_at, library
), other_libraries AS (
    SELECT DISTINCT i.collection, i.library
    FROM p_media_collection_items i
    JOIN p_media_collections c ON c.id = i.collection
    JOIN first_library f ON f.collection = i.collection
    WHERE c.kind = 'playlist' AND i.library <> f.library
)
SELECT collection AS original, library AS gallery, gen_random_uuid() AS copy
FROM other_libraries;

INSERT INTO p_media_collections (id, org, owner, name, kind, shared, created_at, updated_at, gallery)
SELECT s.copy, c.org, c.owner, c.name, c.kind, c.shared, c.created_at, c.updated_at, s.gallery
FROM p_media_collection_gallery_split s
JOIN p_media_collections c ON c.id = s.original;

INSERT INTO p_media_collection_items (collection, position, library, item, added_at)
SELECT s.copy, i.position, i.library, i.item, i.added_at
FROM p_media_collection_gallery_split s
JOIN p_media_collection_items i ON i.collection = s.original AND i.library = s.gallery;

DELETE FROM p_media_collection_items i
USING p_media_collection_gallery_split s
WHERE i.collection = s.original AND i.library = s.gallery;

UPDATE p_media_collections c
SET gallery = (
    SELECT i.library
    FROM p_media_collection_items i
    WHERE i.collection = c.id
    ORDER BY i.position, i.added_at, i.library
    LIMIT 1
)
WHERE c.kind = 'playlist';

CREATE INDEX p_media_collections_gallery ON p_media_collections (org, gallery)
WHERE kind = 'playlist';
