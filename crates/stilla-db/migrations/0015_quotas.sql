-- Accounts and quotas (M4.5). Instance-wide settings the instance admin
-- changes at run time (sign-up open, the default quota for new people),
-- and one person's own quota when it differs from the default. A person's
-- quota covers the live files of every workspace they own (history does not
-- count, doc 16; the trash does until it is emptied).
CREATE TABLE stilla_instance_settings (
    key    text  PRIMARY KEY,
    value  jsonb NOT NULL
);

CREATE TABLE stilla_user_quota (
    user_id      uuid   PRIMARY KEY,
    -- Bytes; 0 = unlimited.
    quota_bytes  bigint NOT NULL CHECK (quota_bytes >= 0)
);
