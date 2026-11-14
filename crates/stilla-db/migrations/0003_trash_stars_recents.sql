-- Trash (doc 06): a deleted item is moved under the workspace's internal
-- directory and listed here until restored or purged. Its file rows move
-- with it (path = '~trash/<id>/…'), so history reconnects on restore.
CREATE TABLE IF NOT EXISTS stilla_trash (
    id              UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    original_path   TEXT NOT NULL,
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL,
    size            BIGINT NOT NULL,
    deleted_by      UUID,
    deleted_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS stilla_trash_org ON stilla_trash (organization_id, deleted_at);

-- Per-user marks, keyed on the stable file id so they follow renames.
CREATE TABLE IF NOT EXISTS stilla_stars (
    organization_id UUID NOT NULL,
    user_id         UUID NOT NULL,
    file_id         UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, user_id, file_id)
);
CREATE TABLE IF NOT EXISTS stilla_recents (
    organization_id UUID NOT NULL,
    user_id         UUID NOT NULL,
    file_id         UUID NOT NULL REFERENCES stilla_files(id) ON DELETE CASCADE,
    opened_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, user_id, file_id)
);
CREATE INDEX IF NOT EXISTS stilla_recents_user ON stilla_recents (organization_id, user_id, opened_at DESC);
