-- Links between files (doc 04/07): from a document to the files it links
-- to by id, so backlinks survive renames on both ends.
CREATE TABLE IF NOT EXISTS stilla_links (
    organization_id UUID NOT NULL,
    src_file_id     UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    dst_file_id     UUID NOT NULL,
    PRIMARY KEY (organization_id, src_file_id, dst_file_id)
);
CREATE INDEX IF NOT EXISTS stilla_links_dst ON stilla_links (organization_id, dst_file_id);
