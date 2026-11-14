-- Share links (doc 12): a file or folder anyone with the link can open,
-- read-only, optionally with a password and an end date.
CREATE TABLE stilla_share_link (
    token          text        PRIMARY KEY,
    org            uuid        NOT NULL,
    path           text        NOT NULL,
    created_by     uuid,
    created_at     timestamptz NOT NULL DEFAULT now(),
    expires_at     timestamptz,
    password_hash  text,
    downloads      integer     NOT NULL DEFAULT 0
);
CREATE INDEX stilla_share_link_path ON stilla_share_link (org, path);
