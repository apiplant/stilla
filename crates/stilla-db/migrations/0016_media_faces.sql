-- Face grouping for the Photos kind (doc 19, M4.5): clusters of pictures
-- that contain the same person. A cluster starts unnamed ("Person 1");
-- naming it makes it searchable. Built from an ONNX face model
-- (InsightFace/ArcFace) run as a background job during a photos scan.
CREATE TABLE p_media_people (
    id          uuid        PRIMARY KEY,
    org         uuid        NOT NULL,
    name        text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX p_media_people_org ON p_media_people (org);

CREATE TABLE p_media_faces (
    id          uuid        PRIMARY KEY,
    org         uuid        NOT NULL,
    library     text        NOT NULL,
    item        text        NOT NULL,
    person      uuid        NOT NULL REFERENCES p_media_people (id) ON DELETE CASCADE,
    bbox        jsonb,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX p_media_faces_item ON p_media_faces (org, library, item);
CREATE INDEX p_media_faces_person ON p_media_faces (person);