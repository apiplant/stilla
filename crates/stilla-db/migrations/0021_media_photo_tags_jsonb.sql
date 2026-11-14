-- Tags are arrays of strings; storing them as jsonb matches how the rest of
-- Stilla binds array parameters (as JSON) and keeps the full-text index.
ALTER TABLE p_media_photo_tags ALTER COLUMN tags DROP DEFAULT;
ALTER TABLE p_media_photo_tags
    ALTER COLUMN tags TYPE jsonb USING to_jsonb(tags);
ALTER TABLE p_media_photo_tags
    ALTER COLUMN tags SET DEFAULT '[]'::jsonb;
ALTER TABLE p_media_photo_tags
    ALTER COLUMN tags SET NOT NULL;
