//! Stilla's own tables (docs 04, 16), in apiplant's Postgres database.
//!
//! Every query takes the organisation it acts in: there is no call that
//! reaches another workspace's rows.

use apiplant_db::Db;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use stilla_core::{Error, Result, VfsPath};
use uuid::Uuid;

/// The migrations, in order. Each runs once, inside a transaction.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_workspaces.sql")),
    (
        3,
        include_str!("../migrations/0003_trash_stars_recents.sql"),
    ),
    (4, include_str!("../migrations/0004_jobs.sql")),
    (5, include_str!("../migrations/0005_links.sql")),
    (6, include_str!("../migrations/0006_comments_meta.sql")),
    (7, include_str!("../migrations/0007_media.sql")),
    (8, include_str!("../migrations/0008_services.sql")),
    (9, include_str!("../migrations/0009_media_prefs.sql")),
    (10, include_str!("../migrations/0010_access.sql")),
    (11, include_str!("../migrations/0011_shares.sql")),
    (12, include_str!("../migrations/0012_share_edit.sql")),
    (13, include_str!("../migrations/0013_media_collections.sql")),
    (14, include_str!("../migrations/0014_media_index.sql")),
    (15, include_str!("../migrations/0015_quotas.sql")),
    (16, include_str!("../migrations/0016_media_faces.sql")),
    (
        17,
        include_str!("../migrations/0017_media_face_centroid.sql"),
    ),
    (18, include_str!("../migrations/0018_media_photo_tags.sql")),
    (
        19,
        include_str!("../migrations/0019_media_person_avatar.sql"),
    ),
    (20, include_str!("../migrations/0020_media_tagger.sql")),
    (
        21,
        include_str!("../migrations/0021_media_photo_tags_jsonb.sql"),
    ),
    (22, include_str!("../migrations/0022_service_config.sql")),
    (23, include_str!("../migrations/0023_git_ssh_keys.sql")),
    (24, include_str!("../migrations/0024_git_pull_requests.sql")),
    (25, include_str!("../migrations/0025_git_pull_comments.sql")),
    (
        26,
        include_str!("../migrations/0026_media_collection_gallery.sql"),
    ),
    (27, include_str!("../migrations/0027_folder_passwords.sql")),
];

/// One comment with its author's current name. The join reaches into
/// apiplant's user table only to read a display name; the row stays Stilla's.
const COMMENT_SELECT: &str = "SELECT c.id, c.file_id, c.block_id, c.quote, c.body, c.resolved, \
     c.author_user_id, c.created_at, c.updated_at, \
     coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1), c.author_name) AS author_name \
     FROM stilla_comments c LEFT JOIN apiplant_user u ON u.id = c.author_user_id";

/// Any database error, as the error type everything else speaks.
fn db_err(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::other(format!("database: {e}")))
}

#[derive(Clone)]
pub struct StillaDb {
    db: Db,
}

impl StillaDb {
    pub fn new(db: Db) -> StillaDb {
        StillaDb { db }
    }

    /// Apply the migrations not applied yet. Safe to run from several
    /// processes at once: they queue on an advisory lock.
    pub async fn migrate(&self) -> Result<()> {
        let tx = self.db.connection().begin().await.map_err(db_err)?;
        tx.execute_unprepared(
            "SELECT pg_advisory_xact_lock(7375636); \
             CREATE TABLE IF NOT EXISTS stilla_migrations ( \
                 version BIGINT PRIMARY KEY, applied_at TIMESTAMPTZ NOT NULL DEFAULT now())",
        )
        .await
        .map_err(db_err)?;
        let applied: Vec<i64> = tx
            .query_all(sea_orm::Statement::from_string(
                sea_orm::DatabaseBackend::Postgres,
                "SELECT version FROM stilla_migrations",
            ))
            .await
            .map_err(db_err)?
            .iter()
            .filter_map(|row| row.try_get::<i64>("", "version").ok())
            .collect();
        for (version, sql) in MIGRATIONS {
            if applied.contains(version) {
                continue;
            }
            tracing::info!(version, "applying stilla migration");
            tx.execute_unprepared(sql).await.map_err(db_err)?;
            tx.execute_unprepared(&format!(
                "INSERT INTO stilla_migrations (version) VALUES ({version})"
            ))
            .await
            .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)
    }

    /// Every parameter is sent as text (or a text NULL) and the SQL casts it
    /// (`$2::uuid`, `$4::bigint`). The types must not vary between calls:
    /// prepared statements are cached by their text, so a NULL sent as text
    /// on the first call and a binary bigint on the next is read as text —
    /// "invalid byte sequence for encoding UTF8: 0x00".
    fn statement(sql: &str, params: &[Value]) -> sea_orm::Statement {
        let values: Vec<sea_orm::Value> = params
            .iter()
            .map(|p| match p {
                Value::Null => sea_orm::Value::String(None),
                Value::String(s) => sea_orm::Value::String(Some(Box::new(s.clone()))),
                // Numbers, booleans, arrays and objects as their JSON text.
                other => sea_orm::Value::String(Some(Box::new(other.to_string()))),
            })
            .collect();
        sea_orm::Statement::from_sql_and_values(sea_orm::DatabaseBackend::Postgres, sql, values)
    }

    /// Rows as JSON objects. Statements may be `INSERT … RETURNING` or a
    /// data-modifying `WITH` (which `raw_json` cannot run).
    /// Run a statement and return its rows, for crates that own their own
    /// tables in Stilla's database (the job queue).
    pub async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Value>> {
        self.rows(sql, params).await
    }

    /// Run a statement and return the number of rows it changed.
    pub async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64> {
        self.exec(sql, params).await
    }

    async fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Value>> {
        use sea_orm::FromQueryResult;
        self.db
            .connection()
            .query_all(Self::statement(sql, params))
            .await
            .map_err(db_err)?
            .iter()
            .map(|row| sea_orm::JsonValue::from_query_result(row, "").map_err(db_err))
            .collect()
    }

    async fn exec(&self, sql: &str, params: &[Value]) -> Result<u64> {
        Ok(self
            .db
            .connection()
            .execute(Self::statement(sql, params))
            .await
            .map_err(db_err)?
            .rows_affected())
    }

    // --- workspaces -------------------------------------------------------

    /// The directory an organisation's workspace lives in, if it has one yet.
    pub async fn workspace_dir(&self, org: Uuid) -> Result<Option<String>> {
        let rows = self
            .rows(
                "SELECT dir FROM stilla_workspaces WHERE organization_id = $1::uuid",
                &[json!(org)],
            )
            .await?;
        Ok(rows
            .first()
            .and_then(|r| r["dir"].as_str())
            .map(str::to_owned))
    }

    pub async fn set_workspace_dir(&self, org: Uuid, dir: &str) -> Result<()> {
        self.exec(
            "INSERT INTO stilla_workspaces (organization_id, dir) VALUES ($1::uuid, $2) \
             ON CONFLICT (organization_id) DO UPDATE SET dir = excluded.dir",
            &[json!(org), json!(dir)],
        )
        .await
        .map(|_| ())
    }

    pub async fn workspace_orgs(&self) -> Result<Vec<Uuid>> {
        Ok(self
            .rows(
                "SELECT organization_id::text AS id FROM stilla_workspaces",
                &[],
            )
            .await?
            .into_iter()
            .filter_map(|r| r["id"].as_str().and_then(|s| Uuid::parse_str(s).ok()))
            .collect())
    }

    pub async fn forget_workspace(&self, org: Uuid) -> Result<()> {
        self.exec(
            "DELETE FROM stilla_workspaces WHERE organization_id = $1::uuid",
            &[json!(org)],
        )
        .await
        .map(|_| ())
    }

    // --- files ------------------------------------------------------------

    /// The stable id of the live file at `path`, created on first sight.
    pub async fn file_id(&self, org: Uuid, path: &VfsPath) -> Result<Uuid> {
        // Insert-or-select. When two callers insert the same path at once,
        // the one that loses sees neither its insert nor the other's (not
        // committed yet when its statement began): ask again.
        for _ in 0..5 {
            let rows = self
                .rows(
                    "WITH ins AS ( \
                       INSERT INTO stilla_files (id, organization_id, path) VALUES ($1::uuid, $2::uuid, $3) \
                       ON CONFLICT (organization_id, path) WHERE deleted_at IS NULL DO NOTHING \
                       RETURNING id) \
                     SELECT id FROM ins \
                     UNION ALL \
                     SELECT id FROM stilla_files \
                       WHERE organization_id = $2::uuid AND path = $3 AND deleted_at IS NULL \
                     LIMIT 1",
                    &[json!(Uuid::new_v4()), json!(org), json!(path)],
                )
                .await?;
            if let Some(id) = rows
                .first()
                .and_then(|r| r["id"].as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            {
                return Ok(id);
            }
        }
        Err(db_err("no file id returned"))
    }

    /// The live file at `path`, if it is known.
    pub async fn find_file(&self, org: Uuid, path: &VfsPath) -> Result<Option<Uuid>> {
        let rows = self
            .rows(
                "SELECT id FROM stilla_files \
                 WHERE organization_id = $1::uuid AND path = $2 AND deleted_at IS NULL",
                &[json!(org), json!(path)],
            )
            .await?;
        Ok(rows
            .first()
            .and_then(|r| r["id"].as_str())
            .and_then(|s| Uuid::parse_str(s).ok()))
    }

    /// Where a file lives now, if it is not deleted.
    pub async fn file_path(&self, org: Uuid, file_id: Uuid) -> Result<Option<String>> {
        let rows = self
            .rows(
                "SELECT path FROM stilla_files \
                 WHERE organization_id = $1::uuid AND id = $2::uuid AND deleted_at IS NULL",
                &[json!(org), json!(file_id)],
            )
            .await?;
        Ok(rows
            .first()
            .and_then(|r| r["path"].as_str())
            .map(str::to_owned))
    }

    /// Follow a move: `from` and everything under it now live under `to`.
    pub async fn move_files(&self, org: Uuid, from: &VfsPath, to: &VfsPath) -> Result<u64> {
        self.move_file_rows(org, from.as_str(), to.as_str()).await
    }

    /// [`Self::move_files`] for prefixes that are not workspace paths (the
    /// trash's `~trash/<id>`).
    pub async fn move_file_rows(&self, org: Uuid, from: &str, to: &str) -> Result<u64> {
        self.exec(
            "UPDATE stilla_files SET path = $3 || substr(path, length($2) + 1) \
             WHERE organization_id = $1::uuid AND deleted_at IS NULL \
               AND (path = $2 OR starts_with(path, $2 || '/'))",
            &[json!(org), json!(from), json!(to)],
        )
        .await
    }

    /// Mark `path` and everything under it deleted. Their versions remain.
    pub async fn delete_files(&self, org: Uuid, path: &VfsPath) -> Result<u64> {
        self.delete_file_rows(org, path.as_str()).await
    }

    pub async fn delete_file_rows(&self, org: Uuid, path: &str) -> Result<u64> {
        self.exec(
            "UPDATE stilla_files SET deleted_at = now() \
             WHERE organization_id = $1::uuid AND deleted_at IS NULL \
               AND (path = $2 OR starts_with(path, $2 || '/'))",
            &[json!(org), json!(path)],
        )
        .await
    }

    // --- links ----------------------------------------------------------------

    /// Replace the links going out of `src`.
    pub async fn set_links(&self, org: Uuid, src: Uuid, dsts: &[Uuid]) -> Result<()> {
        self.exec(
            "DELETE FROM stilla_links WHERE organization_id = $1::uuid AND src_file_id = $2::uuid",
            &[json!(org), json!(src)],
        )
        .await?;
        for dst in dsts {
            self.exec(
                "INSERT INTO stilla_links (organization_id, src_file_id, dst_file_id) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid) ON CONFLICT DO NOTHING",
                &[json!(org), json!(src), json!(dst)],
            )
            .await?;
        }
        Ok(())
    }

    /// Live files linking to `dst`.
    pub async fn backlinks(&self, org: Uuid, dst: Uuid) -> Result<Vec<String>> {
        self.paths(
            "SELECT f.path FROM stilla_links l JOIN stilla_files f ON f.id = l.src_file_id \
             WHERE l.organization_id = $1::uuid AND l.dst_file_id = $2::uuid \
               AND f.deleted_at IS NULL AND f.path NOT LIKE '~%' ORDER BY f.path",
            &[json!(org), json!(dst)],
        )
        .await
    }

    // --- comments and page meta -------------------------------------------

    /// Every comment on a file, oldest first.
    pub async fn comments(&self, org: Uuid, file_id: Uuid) -> Result<Vec<Comment>> {
        self.rows(
            &format!(
                "{COMMENT_SELECT} \
                 WHERE c.organization_id = $1::uuid AND c.file_id = $2::uuid \
                 ORDER BY c.created_at"
            ),
            &[json!(org), json!(file_id)],
        )
        .await?
        .into_iter()
        .map(Comment::from_row)
        .collect()
    }

    /// One comment, for checking who wrote it before an edit.
    pub async fn comment(&self, org: Uuid, id: Uuid) -> Result<Option<Comment>> {
        self.rows(
            &format!("{COMMENT_SELECT} WHERE c.organization_id = $1::uuid AND c.id = $2::uuid"),
            &[json!(org), json!(id)],
        )
        .await?
        .into_iter()
        .next()
        .map(Comment::from_row)
        .transpose()
    }

    /// Add a comment to a file. `author_name` is the fallback when the
    /// account is gone.
    #[allow(clippy::too_many_arguments)]
    pub async fn comment_add(
        &self,
        org: Uuid,
        file_id: Uuid,
        author: Option<Uuid>,
        author_name: &str,
        block_id: Option<&str>,
        quote: &str,
        body: &str,
    ) -> Result<Comment> {
        let id = Uuid::new_v4();
        self.exec(
            "INSERT INTO stilla_comments \
               (id, organization_id, file_id, block_id, quote, body, author_user_id, author_name) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, nullif($4, ''), $5, $6, $7::uuid, $8)",
            &[
                json!(id),
                json!(org),
                json!(file_id),
                json!(block_id.unwrap_or_default()),
                json!(quote),
                json!(body),
                json!(author),
                json!(author_name),
            ],
        )
        .await?;
        self.comment(org, id)
            .await?
            .ok_or_else(|| db_err("comment vanished after insert"))
    }

    /// Change a comment's body and/or whether it is resolved.
    pub async fn comment_update(
        &self,
        org: Uuid,
        id: Uuid,
        body: Option<&str>,
        resolved: Option<bool>,
    ) -> Result<Comment> {
        self.exec(
            "UPDATE stilla_comments SET \
               body = coalesce($3, body), \
               resolved = coalesce($4::boolean, resolved), \
               updated_at = now() \
             WHERE organization_id = $1::uuid AND id = $2::uuid",
            &[json!(org), json!(id), json!(body), json!(resolved)],
        )
        .await?;
        self.comment(org, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("comment {id}")))
    }

    pub async fn comment_delete(&self, org: Uuid, id: Uuid) -> Result<()> {
        self.exec(
            "DELETE FROM stilla_comments WHERE organization_id = $1::uuid AND id = $2::uuid",
            &[json!(org), json!(id)],
        )
        .await
        .map(|_| ())
    }

    /// What to call somebody, for a comment's author.
    pub async fn user_name(&self, user: Uuid) -> Result<String> {
        Ok(self
            .rows(
                "SELECT coalesce(nullif(display_name, ''), split_part(email, '@', 1)) AS name \
                 FROM apiplant_user WHERE id = $1::uuid",
                &[json!(user)],
            )
            .await?
            .first()
            .and_then(|r| r["name"].as_str())
            .unwrap_or("Someone")
            .to_string())
    }

    /// A file's page icon and cover (`None` for neither).
    pub async fn file_meta(&self, org: Uuid, file_id: Uuid) -> Result<PageMeta> {
        Ok(self
            .rows(
                "SELECT icon, cover FROM stilla_file_meta \
                 WHERE organization_id = $1::uuid AND file_id = $2::uuid",
                &[json!(org), json!(file_id)],
            )
            .await?
            .first()
            .map(|r| PageMeta {
                icon: r["icon"].as_str().map(str::to_owned),
                cover: r["cover"].as_str().map(str::to_owned),
            })
            .unwrap_or_default())
    }

    /// Set a file's icon and cover; `None` clears one.
    pub async fn set_file_meta(
        &self,
        org: Uuid,
        file_id: Uuid,
        icon: Option<&str>,
        cover: Option<&str>,
    ) -> Result<PageMeta> {
        self.exec(
            "INSERT INTO stilla_file_meta (organization_id, file_id, icon, cover) \
             VALUES ($1::uuid, $2::uuid, $3, $4) \
             ON CONFLICT (organization_id, file_id) DO UPDATE SET \
               icon = excluded.icon, cover = excluded.cover, updated_at = now()",
            &[json!(org), json!(file_id), json!(icon), json!(cover)],
        )
        .await?;
        self.file_meta(org, file_id).await
    }

    /// Fold a new capture into the latest version instead of adding one
    /// (doc 16: coalescing). Chunk references move from the old content to
    /// the new; chunks nothing refers to any more are returned for removal.
    pub async fn replace_version(
        &self,
        org: Uuid,
        id: i64,
        v: NewVersion<'_>,
    ) -> Result<(Version, Vec<String>)> {
        let old = self.get_version(org, id).await?;
        let rows = self
            .rows(
                "UPDATE stilla_file_versions SET size = $3::bigint, content_hash = $4, manifest = $5::jsonb, \
                   mime = $6, author_user_id = $7::uuid, path_at_version = $8, created_at = now() \
                 WHERE organization_id = $1::uuid AND id = $2::bigint RETURNING *",
                &[
                    json!(org),
                    json!(id),
                    json!(v.size),
                    json!(v.content_hash),
                    json!(v.chunks),
                    json!(v.mime),
                    json!(v.author),
                    json!(v.path),
                ],
            )
            .await?;
        for chunk in v.chunks {
            self.exec(
                "INSERT INTO stilla_chunk_refs (organization_id, hash, refcount, size) \
                 VALUES ($1::uuid, $2, 1, $3::bigint) \
                 ON CONFLICT (organization_id, hash) DO UPDATE SET refcount = stilla_chunk_refs.refcount + 1",
                &[json!(org), json!(chunk.hash), json!(chunk.size)],
            )
            .await?;
        }
        for chunk in &old.chunks {
            self.exec(
                "UPDATE stilla_chunk_refs SET refcount = refcount - 1 WHERE organization_id = $1::uuid AND hash = $2",
                &[json!(org), json!(chunk.hash)],
            )
            .await?;
        }
        let unused = self
            .rows(
                "DELETE FROM stilla_chunk_refs WHERE organization_id = $1::uuid AND refcount <= 0 RETURNING hash",
                &[json!(org)],
            )
            .await?
            .into_iter()
            .filter_map(|r| r["hash"].as_str().map(str::to_owned))
            .collect();
        let version = rows
            .into_iter()
            .next()
            .map(Version::from_row)
            .transpose()?
            .ok_or_else(|| Error::NotFound(format!("version {id}")))?;
        Ok((version, unused))
    }

    // --- trash --------------------------------------------------------------

    pub async fn trash_insert(&self, org: Uuid, item: &TrashItem) -> Result<()> {
        self.exec(
            "INSERT INTO stilla_trash (id, organization_id, original_path, name, kind, size, deleted_by) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::bigint, $7::uuid)",
            &[
                json!(item.id),
                json!(org),
                json!(item.original_path),
                json!(item.name),
                json!(item.kind),
                json!(item.size),
                json!(item.deleted_by),
            ],
        )
        .await
        .map(|_| ())
    }

    pub async fn trash_list(&self, org: Uuid) -> Result<Vec<TrashItem>> {
        self.rows(
            "SELECT * FROM stilla_trash WHERE organization_id = $1::uuid ORDER BY deleted_at DESC",
            &[json!(org)],
        )
        .await?
        .into_iter()
        .map(TrashItem::from_row)
        .collect()
    }

    pub async fn trash_get(&self, org: Uuid, id: Uuid) -> Result<TrashItem> {
        self.rows(
            "SELECT * FROM stilla_trash WHERE organization_id = $1::uuid AND id = $2::uuid",
            &[json!(org), json!(id)],
        )
        .await?
        .into_iter()
        .next()
        .map(TrashItem::from_row)
        .transpose()?
        .ok_or_else(|| Error::NotFound(format!("trash item {id}")))
    }

    pub async fn trash_remove(&self, org: Uuid, id: Uuid) -> Result<()> {
        self.exec(
            "DELETE FROM stilla_trash WHERE organization_id = $1::uuid AND id = $2::uuid",
            &[json!(org), json!(id)],
        )
        .await
        .map(|_| ())
    }

    /// Trash items older than `days`, every workspace (for the purge job).
    pub async fn trash_expired(&self, days: i64) -> Result<Vec<(Uuid, TrashItem)>> {
        self.rows(
            "SELECT * FROM stilla_trash WHERE deleted_at < now() - ($1::bigint * interval '1 day')",
            &[json!(days)],
        )
        .await?
        .into_iter()
        .map(|row| {
            let org = Uuid::parse_str(row["organization_id"].as_str().unwrap_or_default())
                .map_err(db_err)?;
            Ok((org, TrashItem::from_row(row)?))
        })
        .collect()
    }

    // --- stars and recents ---------------------------------------------------

    pub async fn star(&self, org: Uuid, user: Uuid, file_id: Uuid, on: bool) -> Result<()> {
        let sql = if on {
            "INSERT INTO stilla_stars (organization_id, user_id, file_id) \
             VALUES ($1::uuid, $2::uuid, $3::uuid) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM stilla_stars WHERE organization_id = $1::uuid AND user_id = $2::uuid \
             AND file_id = $3::uuid"
        };
        self.exec(sql, &[json!(org), json!(user), json!(file_id)])
            .await
            .map(|_| ())
    }

    pub async fn touch_recent(&self, org: Uuid, user: Uuid, file_id: Uuid) -> Result<()> {
        self.exec(
            "INSERT INTO stilla_recents (organization_id, user_id, file_id) \
             VALUES ($1::uuid, $2::uuid, $3::uuid) \
             ON CONFLICT (organization_id, user_id, file_id) DO UPDATE SET opened_at = now()",
            &[json!(org), json!(user), json!(file_id)],
        )
        .await
        .map(|_| ())
    }

    /// Paths of the user's starred live files, newest star first.
    pub async fn starred_paths(&self, org: Uuid, user: Uuid) -> Result<Vec<String>> {
        self.paths(
            "SELECT f.path FROM stilla_stars s JOIN stilla_files f ON f.id = s.file_id \
             WHERE s.organization_id = $1::uuid AND s.user_id = $2::uuid AND f.deleted_at IS NULL \
             AND f.path NOT LIKE '~%' ORDER BY s.created_at DESC",
            &[json!(org), json!(user)],
        )
        .await
    }

    /// Paths of the user's recently opened live files, newest first.
    pub async fn recent_paths(&self, org: Uuid, user: Uuid, limit: i64) -> Result<Vec<String>> {
        self.paths(
            "SELECT f.path FROM stilla_recents r JOIN stilla_files f ON f.id = r.file_id \
             WHERE r.organization_id = $1::uuid AND r.user_id = $2::uuid AND f.deleted_at IS NULL \
             AND f.path NOT LIKE '~%' ORDER BY r.opened_at DESC LIMIT $3::bigint",
            &[json!(org), json!(user), json!(limit)],
        )
        .await
    }

    /// Which of the paths in `dir` (direct children) the user starred.
    pub async fn starred_in(&self, org: Uuid, user: Uuid, dir: &VfsPath) -> Result<Vec<String>> {
        let prefix = if dir.is_root() {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        self.paths(
            "SELECT f.path FROM stilla_stars s JOIN stilla_files f ON f.id = s.file_id \
             WHERE s.organization_id = $1::uuid AND s.user_id = $2::uuid AND f.deleted_at IS NULL \
             AND starts_with(f.path, $3) AND position('/' in substr(f.path, length($3) + 1)) = 0",
            &[json!(org), json!(user), json!(prefix)],
        )
        .await
    }

    async fn paths(&self, sql: &str, params: &[Value]) -> Result<Vec<String>> {
        Ok(self
            .rows(sql, params)
            .await?
            .into_iter()
            .filter_map(|r| r["path"].as_str().map(str::to_owned))
            .collect())
    }

    // --- versions ---------------------------------------------------------

    /// The newest version of a file.
    pub async fn latest_version(&self, org: Uuid, file_id: Uuid) -> Result<Option<Version>> {
        let rows = self
            .rows(
                "SELECT * FROM stilla_file_versions \
                 WHERE organization_id = $1::uuid AND file_id = $2::uuid \
                 ORDER BY seq DESC LIMIT 1",
                &[json!(org), json!(file_id)],
            )
            .await?;
        rows.into_iter().next().map(Version::from_row).transpose()
    }

    /// Record a version (the next `seq` of its file) and count its chunks.
    pub async fn insert_version(&self, org: Uuid, v: NewVersion<'_>) -> Result<Version> {
        let rows = self
            .rows(
                "WITH ins AS ( \
                   INSERT INTO stilla_file_versions \
                     (organization_id, file_id, seq, path_at_version, size, content_hash, \
                      manifest, mime, author_user_id, source) \
                   SELECT $1::uuid, $2::uuid, \
                     coalesce((SELECT max(seq) FROM stilla_file_versions WHERE file_id = $2::uuid), 0) + 1, \
                     $3, $4::bigint, $5, $6::jsonb, $7, $8::uuid, $9 \
                   RETURNING *) \
                 SELECT * FROM ins",
                &[
                    json!(org),
                    json!(v.file_id),
                    json!(v.path),
                    json!(v.size),
                    json!(v.content_hash),
                    json!(v.chunks),
                    json!(v.mime),
                    json!(v.author),
                    json!(v.source),
                ],
            )
            .await?;
        let version = rows
            .into_iter()
            .next()
            .map(Version::from_row)
            .transpose()?
            .ok_or_else(|| db_err("no version returned"))?;
        for chunk in v.chunks {
            self.exec(
                "INSERT INTO stilla_chunk_refs (organization_id, hash, refcount, size) \
                 VALUES ($1::uuid, $2, 1, $3::bigint) \
                 ON CONFLICT (organization_id, hash) \
                 DO UPDATE SET refcount = stilla_chunk_refs.refcount + 1",
                &[json!(org), json!(chunk.hash), json!(chunk.size)],
            )
            .await?;
        }
        Ok(version)
    }

    /// A file's versions, newest first.
    pub async fn list_versions(&self, org: Uuid, file_id: Uuid) -> Result<Vec<Version>> {
        self.rows(
            "SELECT * FROM stilla_file_versions \
             WHERE organization_id = $1::uuid AND file_id = $2::uuid ORDER BY seq DESC",
            &[json!(org), json!(file_id)],
        )
        .await?
        .into_iter()
        .map(Version::from_row)
        .collect()
    }

    pub async fn get_version(&self, org: Uuid, id: i64) -> Result<Version> {
        self.rows(
            "SELECT * FROM stilla_file_versions WHERE organization_id = $1::uuid AND id = $2::bigint",
            &[json!(org), json!(id)],
        )
        .await?
        .into_iter()
        .next()
        .map(Version::from_row)
        .transpose()?
        .ok_or_else(|| Error::NotFound(format!("version {id}")))
    }

    /// Set a version's label (empty clears it) and/or pin.
    pub async fn set_version_meta(
        &self,
        org: Uuid,
        id: i64,
        label: Option<&str>,
        pinned: Option<bool>,
    ) -> Result<Version> {
        let rows = self
            .rows(
                "UPDATE stilla_file_versions SET \
                   label = CASE WHEN $3::boolean THEN nullif($4, '') ELSE label END, \
                   pinned = coalesce($5::boolean, pinned) \
                 WHERE organization_id = $1::uuid AND id = $2::bigint RETURNING *",
                &[
                    json!(org),
                    json!(id),
                    json!(label.is_some()),
                    json!(label.unwrap_or_default()),
                    json!(pinned),
                ],
            )
            .await?;
        rows.into_iter()
            .next()
            .map(Version::from_row)
            .transpose()?
            .ok_or_else(|| Error::NotFound(format!("version {id}")))
    }

    /// Every version in a workspace, for retention: id, file, path, creation
    /// (epoch seconds), pin, and whether its file is still live.
    pub async fn retention_candidates(&self, org: Uuid) -> Result<Vec<Value>> {
        self.rows(
            "SELECT v.id, v.file_id::text AS file_id, v.path_at_version AS path, \
                    extract(epoch FROM v.created_at)::bigint AS created, v.pinned, \
                    (f.deleted_at IS NULL AND f.path NOT LIKE '~%') AS live, f.path AS current_path \
             FROM stilla_file_versions v JOIN stilla_files f ON f.id = v.file_id \
             WHERE v.organization_id = $1::uuid",
            &[json!(org)],
        )
        .await
    }

    /// Delete versions; return the chunk hashes whose last reference went.
    pub async fn delete_versions(&self, org: Uuid, ids: &[i64]) -> Result<Vec<String>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let deleted = self
            .rows(
                "DELETE FROM stilla_file_versions WHERE organization_id = $1::uuid \
                 AND id IN (SELECT jsonb_array_elements_text($2::jsonb)::bigint) RETURNING manifest",
                &[json!(org), json!(ids)],
            )
            .await?;
        let mut hashes: Vec<String> = Vec::new();
        for row in deleted {
            let chunks: Vec<ChunkRef> =
                serde_json::from_value(row["manifest"].clone()).map_err(db_err)?;
            hashes.extend(chunks.into_iter().map(|c| c.hash));
        }
        for hash in &hashes {
            self.exec(
                "UPDATE stilla_chunk_refs SET refcount = refcount - 1 \
                 WHERE organization_id = $1::uuid AND hash = $2",
                &[json!(org), json!(hash)],
            )
            .await?;
        }
        Ok(self
            .rows(
                "DELETE FROM stilla_chunk_refs WHERE organization_id = $1::uuid AND refcount <= 0 \
                 RETURNING hash",
                &[json!(org)],
            )
            .await?
            .into_iter()
            .filter_map(|r| r["hash"].as_str().map(str::to_owned))
            .collect())
    }

    /// The newest version of each file at time `at` (RFC 3339), with the
    /// path it had then, leaving out files deleted or trashed before `at`.
    pub async fn versions_as_of(&self, org: Uuid, at: &str) -> Result<Vec<Version>> {
        self.rows(
            "SELECT * FROM ( \
               SELECT DISTINCT ON (v.file_id) v.* FROM stilla_file_versions v \
               WHERE v.organization_id = $1::uuid AND v.created_at <= $2::timestamptz \
               ORDER BY v.file_id, v.seq DESC) latest \
             WHERE NOT EXISTS ( \
               SELECT 1 FROM stilla_fs_events e \
               WHERE e.organization_id = $1::uuid AND e.file_id = latest.file_id \
                 AND e.kind IN ('delete', 'trash') \
                 AND e.at > latest.created_at AND e.at <= $2::timestamptz)",
            &[json!(org), json!(at)],
        )
        .await?
        .into_iter()
        .map(Version::from_row)
        .collect()
    }

    /// Retention rules (the `version_retention` resource) of a workspace.
    pub async fn retention_rules(&self, org: Uuid) -> Result<Vec<Value>> {
        self.rows(
            "SELECT * FROM stilla_version_retention WHERE organization_id = $1::uuid",
            &[json!(org)],
        )
        .await
    }

    // --- events -----------------------------------------------------------

    pub async fn record_event(&self, org: Uuid, e: EventRow<'_>) -> Result<()> {
        self.exec(
            "INSERT INTO stilla_fs_events \
               (organization_id, file_id, kind, from_path, to_path, version_id, user_id) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::bigint, $7::uuid)",
            &[
                json!(org),
                json!(e.file_id),
                json!(e.kind),
                json!(e.from),
                json!(e.to),
                json!(e.version_id),
                json!(e.user),
            ],
        )
        .await
        .map(|_| ())
    }
}

/// A comment on a file (doc 07): anchored to a block by a hash of its text
/// and the quote itself.
#[derive(Debug, Clone, Serialize)]
pub struct Comment {
    pub id: Uuid,
    pub file_id: Uuid,
    pub block_id: Option<String>,
    pub quote: String,
    pub body: String,
    pub resolved: bool,
    pub author_user_id: Option<Uuid>,
    pub author_name: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Comment {
    fn from_row(row: Value) -> Result<Comment> {
        let s = |k: &str| row[k].as_str().unwrap_or_default().to_string();
        Ok(Comment {
            id: Uuid::parse_str(&s("id")).map_err(db_err)?,
            file_id: Uuid::parse_str(&s("file_id")).map_err(db_err)?,
            block_id: row["block_id"].as_str().map(str::to_owned),
            quote: s("quote"),
            body: s("body"),
            resolved: row["resolved"].as_bool().unwrap_or(false),
            author_user_id: row["author_user_id"]
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok()),
            author_name: s("author_name"),
            created_at: s("created_at"),
            updated_at: s("updated_at"),
        })
    }
}

/// The icon and cover shown above a page (doc 07), stored in the database so
/// a co-editing save never races them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PageMeta {
    pub icon: Option<String>,
    pub cover: Option<String>,
}

/// One chunk of a version's content.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChunkRef {
    pub hash: String,
    pub size: u64,
}

pub struct NewVersion<'a> {
    pub file_id: Uuid,
    pub path: &'a VfsPath,
    pub size: u64,
    pub content_hash: &'a str,
    pub chunks: &'a [ChunkRef],
    pub mime: &'a str,
    pub author: Option<Uuid>,
    pub source: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Version {
    pub id: i64,
    pub file_id: Uuid,
    pub seq: i64,
    pub path: String,
    pub size: u64,
    pub content_hash: String,
    #[serde(skip)]
    pub chunks: Vec<ChunkRef>,
    pub mime: String,
    pub author_user_id: Option<Uuid>,
    pub source: String,
    pub label: Option<String>,
    pub pinned: bool,
    pub created_at: String,
}

impl Version {
    fn from_row(row: Value) -> Result<Version> {
        let s = |k: &str| row[k].as_str().unwrap_or_default().to_string();
        Ok(Version {
            id: row["id"].as_i64().unwrap_or_default(),
            file_id: Uuid::parse_str(&s("file_id")).map_err(db_err)?,
            seq: row["seq"].as_i64().unwrap_or_default(),
            path: s("path_at_version"),
            size: row["size"].as_u64().unwrap_or_default(),
            content_hash: s("content_hash"),
            chunks: serde_json::from_value(row["manifest"].clone()).map_err(db_err)?,
            mime: s("mime"),
            author_user_id: row["author_user_id"]
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok()),
            source: s("source"),
            label: row["label"].as_str().map(str::to_owned),
            pinned: row["pinned"].as_bool().unwrap_or(false),
            created_at: s("created_at"),
        })
    }
}

#[derive(Default)]
pub struct EventRow<'a> {
    pub file_id: Option<Uuid>,
    pub kind: &'a str,
    pub from: Option<&'a VfsPath>,
    pub to: Option<&'a VfsPath>,
    pub version_id: Option<i64>,
    pub user: Option<Uuid>,
}

/// Something in the trash.
#[derive(Debug, Clone, Serialize)]
pub struct TrashItem {
    pub id: Uuid,
    pub original_path: String,
    pub name: String,
    /// `file` or `dir`.
    pub kind: String,
    pub size: i64,
    pub deleted_by: Option<Uuid>,
    pub deleted_at: String,
}

impl TrashItem {
    fn from_row(row: Value) -> Result<TrashItem> {
        let s = |k: &str| row[k].as_str().unwrap_or_default().to_string();
        Ok(TrashItem {
            id: Uuid::parse_str(&s("id")).map_err(db_err)?,
            original_path: s("original_path"),
            name: s("name"),
            kind: s("kind"),
            size: row["size"].as_i64().unwrap_or_default(),
            deleted_by: row["deleted_by"]
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok()),
            deleted_at: s("deleted_at"),
        })
    }

    /// Where its file rows live while it is in the trash.
    pub fn rows_prefix(&self) -> String {
        format!("~trash/{}", self.id)
    }
}
