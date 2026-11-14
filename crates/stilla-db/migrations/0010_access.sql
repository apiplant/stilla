-- Who may see and change what inside a workspace (doc 12 "Authorization").
-- The membership role sets the default on the whole workspace; these rows
-- refine it under a path. `subject` is `user:<uuid>`, `role:<name>` or
-- `everyone`; `access` is `none`, `read` or `write`. The most specific path
-- wins, then a user over a role over everyone, then `none` over the rest.
CREATE TABLE stilla_acl_grant (
    id          uuid        PRIMARY KEY,
    org         uuid        NOT NULL,
    path        text        NOT NULL,
    subject     text        NOT NULL,
    access      text        NOT NULL CHECK (access IN ('none', 'read', 'write')),
    created_by  uuid,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (org, path, subject)
);
CREATE INDEX stilla_acl_grant_org ON stilla_acl_grant (org);
