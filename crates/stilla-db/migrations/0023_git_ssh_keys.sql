CREATE TABLE stilla_git_ssh_key (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES apiplant_user(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    fingerprint TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX stilla_git_ssh_key_user ON stilla_git_ssh_key(user_id);
