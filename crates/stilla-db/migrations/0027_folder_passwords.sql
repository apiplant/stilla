CREATE TABLE stilla_folder_password (
    org uuid NOT NULL,
    path text NOT NULL,
    revision uuid NOT NULL,
    password_hash text NOT NULL,
    PRIMARY KEY (org, path)
);
