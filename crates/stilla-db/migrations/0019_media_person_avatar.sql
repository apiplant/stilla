-- The face a person picked for their avatar: the photo it is in and the box
-- of that face, so the UI can crop the same picture every time. NULL means
-- "use the first face found".
ALTER TABLE p_media_people ADD COLUMN avatar jsonb;
