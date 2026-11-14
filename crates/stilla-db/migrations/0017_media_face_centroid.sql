-- Keep a cluster's ArcFace centroid so a rescan can recognise the people it
-- already had (and keep their names) instead of minting a fresh UUID for
-- every face group. A photo can hold more than one face of the same person
-- (and a face group spans several photos), so rows stay per face.
ALTER TABLE p_media_people ADD COLUMN centroid jsonb;

CREATE INDEX p_media_faces_once ON p_media_faces (org, library, item, person);
