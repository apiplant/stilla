-- Stilla-owned tables (docs 04, 16). Every row carries organization_id;
-- nothing here is an apiplant resource.

CREATE TABLE IF NOT EXISTS stilla_files (
    id              UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    path            TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Set when the file is deleted; its versions stay restorable (doc 16).
    deleted_at      TIMESTAMPTZ
);
-- One live file per path; deleted ones keep theirs for history.
CREATE UNIQUE INDEX IF NOT EXISTS stilla_files_live_path
    ON stilla_files (organization_id, path) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS stilla_file_versions (
    id              BIGSERIAL PRIMARY KEY,
    organization_id UUID NOT NULL,
    file_id         UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    seq             BIGINT NOT NULL,
    path_at_version TEXT NOT NULL,
    size            BIGINT NOT NULL,
    content_hash    TEXT NOT NULL,
    manifest        JSONB NOT NULL,
    mime            TEXT NOT NULL,
    author_user_id  UUID,
    source          TEXT NOT NULL,
    label           TEXT,
    pinned          BOOLEAN NOT NULL DEFAULT false,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (file_id, seq)
);
CREATE INDEX IF NOT EXISTS stilla_file_versions_org ON stilla_file_versions (organization_id);

CREATE TABLE IF NOT EXISTS stilla_fs_events (
    id              BIGSERIAL PRIMARY KEY,
    organization_id UUID NOT NULL,
    file_id         UUID,
    kind            TEXT NOT NULL,
    from_path       TEXT,
    to_path         TEXT,
    version_id      BIGINT,
    user_id         UUID,
    at              TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS stilla_fs_events_org_at ON stilla_fs_events (organization_id, at);

CREATE TABLE IF NOT EXISTS stilla_chunk_refs (
    organization_id UUID NOT NULL,
    hash            TEXT NOT NULL,
    refcount        BIGINT NOT NULL,
    size            BIGINT NOT NULL,
    PRIMARY KEY (organization_id, hash)
);
