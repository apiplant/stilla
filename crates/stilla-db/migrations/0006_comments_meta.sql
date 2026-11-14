-- Pages: the icon and cover shown above a document (doc 07), and comments
-- anchored to a block, shared by every file kind (doc 07, doc 04). Both are
-- Stilla's own rows; the file itself is unchanged.
CREATE TABLE IF NOT EXISTS stilla_file_meta (
    organization_id UUID NOT NULL,
    file_id         UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    icon            TEXT,
    cover           TEXT,
    props           JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, file_id)
);

CREATE TABLE IF NOT EXISTS stilla_comments (
    id              UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    file_id         UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    -- The block the comment is on: a hash of its text at the time, and the
    -- quote itself, so the comment can find its block again after a reload.
    block_id        TEXT,
    quote           TEXT NOT NULL DEFAULT '',
    body            TEXT NOT NULL,
    resolved        BOOLEAN NOT NULL DEFAULT false,
    author_user_id  UUID,
    author_name     TEXT NOT NULL DEFAULT '',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS stilla_comments_file
    ON stilla_comments (organization_id, file_id, created_at);
