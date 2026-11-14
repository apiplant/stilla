//! Account SSH keys and the Git-only SSH listener.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ntex::web::{self, HttpRequest, HttpResponse};
use russh::keys::{Algorithm, HashAlg, PrivateKey, PublicKey, ssh_key::LineEnding};
use russh::server::{self, Auth, Msg, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, VfsPath};
use stilla_plugin_api::{AppState, Caller, State, access::Who};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use uuid::Uuid;

static TRANSPORT: OnceLock<(u16, Option<String>, String)> = OnceLock::new();
static ORGANIZATION_TABLE: OnceLock<String> = OnceLock::new();
static PACKS: Semaphore = Semaphore::const_new(4);

pub(crate) fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.service(
        web::resource("/api/settings/git-ssh")
            .route(web::get().to(list))
            .route(web::post().to(add)),
    )
    .route("/api/settings/git-ssh/{id}", web::delete().to(remove));
}

async fn account(state: &AppState, req: &HttpRequest) -> stilla_core::Result<Uuid> {
    let caller = Caller::resolve(state, req).await;
    let principal = caller.principal.as_ref().ok_or(Error::Unauthorized)?;
    if principal.impersonator.is_some() || principal.org_lock.is_some() {
        return Err(Error::Forbidden(
            "SSH keys are available in a personal session".into(),
        ));
    }
    if req.headers().contains_key("x-api-key") || req.headers().contains_key("authorization") {
        return Err(Error::Forbidden("Sign in to manage your SSH keys".into()));
    }
    Ok(principal.user_id)
}

pub(crate) fn transport_info() -> Option<serde_json::Value> {
    TRANSPORT.get().map(
        |(port, host, fingerprint)| json!({"port": port, "host": host, "fingerprint": fingerprint}),
    )
}

async fn list(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let user = vfs!(account(&state, &req).await);
    let keys = vfs!(crate::fs::files().db.query(
        "SELECT id::text, label, fingerprint, created_at::text FROM stilla_git_ssh_key WHERE user_id = $1::uuid ORDER BY created_at DESC",
        &[json!(user)],
    ).await);
    HttpResponse::Ok()
        .header("Cache-Control", "no-store")
        .json(&json!({
            "keys": keys,
            "transport": transport_info()
        }))
}

#[derive(Deserialize)]
struct NewKey {
    label: String,
    key: String,
}

async fn add(
    state: State<AppState>,
    req: HttpRequest,
    form: web::types::Json<NewKey>,
) -> HttpResponse {
    let user = vfs!(account(&state, &req).await);
    let label = form.label.trim();
    if label.is_empty() || label.chars().count() > 100 || label.chars().any(char::is_control) {
        return crate::fs::fail(Error::BadRequest(
            "Enter a key name up to 100 characters".into(),
        ));
    }
    let text = form.key.trim();
    if text.len() > 8192 || text.lines().count() != 1 {
        return crate::fs::fail(Error::BadRequest(
            "Paste or upload one OpenSSH public key under 8 KiB".into(),
        ));
    }
    let Ok(key) = PublicKey::from_openssh(text) else {
        return crate::fs::fail(Error::BadRequest(
            "Paste or upload one OpenSSH public key (.pub)".into(),
        ));
    };
    if !matches!(
        key.algorithm(),
        Algorithm::Ed25519 | Algorithm::Ecdsa { .. } | Algorithm::Rsa { .. }
    ) {
        return crate::fs::fail(Error::BadRequest(
            "Use one Ed25519, ECDSA or RSA OpenSSH public key".into(),
        ));
    }
    let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
    let rows = vfs!(crate::fs::files().db.query(
        "INSERT INTO stilla_git_ssh_key (id, user_id, label, fingerprint) VALUES ($1::uuid, $2::uuid, $3, $4)          ON CONFLICT (fingerprint) DO NOTHING RETURNING id::text, label, fingerprint, created_at::text",
        &[json!(Uuid::new_v4()), json!(user), json!(label), json!(fingerprint)],
    ).await);
    match rows.first() {
        Some(row) => HttpResponse::Created().json(row),
        None => crate::fs::fail(Error::AlreadyExists("SSH public key".into())),
    }
}

async fn remove(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let user = vfs!(account(&state, &req).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return HttpResponse::NotFound().build();
    };
    let count = vfs!(
        crate::fs::files()
            .db
            .execute(
                "DELETE FROM stilla_git_ssh_key WHERE id = $1::uuid AND user_id = $2::uuid",
                &[json!(id), json!(user)],
            )
            .await
    );
    if count == 0 {
        HttpResponse::NotFound().build()
    } else {
        HttpResponse::NoContent().build()
    }
}

fn host_key(data_dir: &Path) -> std::io::Result<PrivateKey> {
    let path = data_dir.join("git-ssh-host-key");
    if !path.exists() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
            .map_err(std::io::Error::other)?;
        let secret = key
            .to_openssh(LineEnding::LF)
            .map_err(std::io::Error::other)?;
        let mut temp = tempfile::NamedTempFile::new_in(data_dir)?;
        temp.write_all(secret.as_bytes())?;
        temp.as_file().sync_all()?;
        if let Err(error) = temp.persist_noclobber(&path)
            && error.error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(error.error);
        }
    }
    russh::keys::load_secret_key(path, None).map_err(std::io::Error::other)
}

pub async fn start(
    data_dir: &Path,
    bind: &str,
    port: u16,
    public_host: Option<String>,
    organization_table: String,
) -> std::io::Result<()> {
    let key = host_key(data_dir)?;
    let fingerprint = key.public_key().fingerprint(HashAlg::Sha256);
    let listener = TcpListener::bind((bind, port)).await?;
    let port = listener.local_addr()?.port();
    let config = Arc::new(server::Config {
        keys: vec![key],
        methods: MethodSet::from(&[MethodKind::PublicKey][..]),
        inactivity_timeout: Some(Duration::from_secs(60)),
        max_auth_attempts: 6,
        ..Default::default()
    });
    let _ = TRANSPORT.set((port, public_host, fingerprint.to_string()));
    let _ = ORGANIZATION_TABLE.set(organization_table);
    tracing::info!(%bind, port, %fingerprint, "Git SSH listening");
    tokio::spawn(async move {
        if let Err(error) = GitServer.run_on_socket(config, &listener).await {
            tracing::error!(%error, "Git SSH listener stopped");
        }
    });
    Ok(())
}

struct GitServer;

impl server::Server for GitServer {
    type Handler = GitSession;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> GitSession {
        GitSession {
            fingerprint: None,
            workspace_slug: None,
            channel: None,
            started: false,
        }
    }
}

struct GitSession {
    fingerprint: Option<String>,
    workspace_slug: Option<String>,
    channel: Option<Channel<Msg>>,
    started: bool,
}

async fn owner(fingerprint: &str) -> Option<Uuid> {
    crate::fs::files()
        .db
        .query(
            "SELECT user_id::text FROM stilla_git_ssh_key WHERE fingerprint = $1",
            &[json!(fingerprint)],
        )
        .await
        .ok()?
        .first()?["user_id"]
        .as_str()?
        .parse()
        .ok()
}

#[derive(Clone, Copy)]
enum Operation {
    Fetch,
    Push,
}

fn requested_repo(command: &[u8]) -> Option<(VfsPath, Operation)> {
    let command = std::str::from_utf8(command).ok()?;
    let (operation, command) = if let Some(command) = command.strip_prefix("git-upload-pack '") {
        (Operation::Fetch, command)
    } else if let Some(command) = command.strip_prefix("git-receive-pack '") {
        (Operation::Push, command)
    } else {
        return None;
    };
    let cmd = command.strip_suffix("'")?;
    // Git escapes apostrophes and exclamation marks in its quoted path.
    let path = cmd.replace(r"'\''", "'").replace(r"'\!'", "!");
    let tail = path.strip_prefix('/')?;
    let path = if tail == "repo.git" {
        VfsPath::root()
    } else {
        // OpenSSH passes Git's URL-decoded path in the exec request.
        VfsPath::parse(tail.strip_suffix(".git")?).ok()?
    };
    Some((path, operation))
}

async fn organization(slug: &str) -> Option<Uuid> {
    let table = ORGANIZATION_TABLE.get()?;
    let table = format!("\"{}\"", table.replace('"', "\"\""));
    crate::fs::files()
        .db
        .query(
            &format!("SELECT id::text AS id FROM {table} WHERE slug = $1"),
            &[json!(slug)],
        )
        .await
        .ok()?
        .first()?["id"]
        .as_str()?
        .parse()
        .ok()
}

impl server::Handler for GitSession {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if stilla_platform::is_safe_slug(user)
            && !matches!(key.algorithm, Algorithm::Rsa { hash: None })
        {
            let fingerprint = key.public_key.fingerprint(HashAlg::Sha256).to_string();
            if owner(&fingerprint).await.is_some() {
                self.fingerprint = Some(fingerprint);
                self.workspace_slug = Some(user.to_owned());
                return Ok(Auth::Accept);
            }
        }
        Ok(Auth::reject())
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.channel.is_none() && !self.started {
            self.channel = Some(channel);
            reply.accept().await;
        } else {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
        }
        Ok(())
    }

    async fn shell_request(
        &mut self,
        id: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(id)
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let Some((path, operation)) = requested_repo(command) else {
            return session.channel_failure(id);
        };
        let Some(fingerprint) = &self.fingerprint else {
            return session.channel_failure(id);
        };
        let Some(workspace_slug) = &self.workspace_slug else {
            return session.channel_failure(id);
        };
        let Some(mut channel) = self.channel.take().filter(|channel| channel.id() == id) else {
            return session.channel_failure(id);
        };
        let Ok(permit) = PACKS.try_acquire() else {
            return session.channel_failure(id);
        };
        let fingerprint = fingerprint.clone();
        let workspace_slug = workspace_slug.clone();
        self.started = true;
        session.channel_success(id)?;
        tokio::spawn(async move {
            let _permit = permit;
            let repo = find_repo(&fingerprint, &workspace_slug, path, operation).await;
            let result = if let Some((root, dir)) = repo {
                transfer(&root, &dir, &mut channel, operation).await
            } else {
                let _ = channel
                    .extended_data(1, &b"Repository unavailable\n"[..])
                    .await;
                false
            };
            let _ = channel.exit_status(u32::from(!result)).await;
            let _ = channel.eof().await;
            let _ = channel.close().await;
        });
        Ok(())
    }
}

async fn find_repo(
    fingerprint: &str,
    workspace_slug: &str,
    path: VfsPath,
    operation: Operation,
) -> Option<(PathBuf, PathBuf)> {
    let user = owner(fingerprint).await?;
    let org = organization(workspace_slug).await?;
    let who = Who::of_user(org, user).await;
    if !who.member {
        return None;
    }
    let ws = stilla_plugin_api::host()
        .workspaces
        .get_known(org)
        .await
        .ok()?;
    let host = match operation {
        Operation::Fetch => crate::git::repository_for(&who, &ws, &path).await.ok()?,
        Operation::Push => crate::git::repository_for_write(&who, &ws, &path)
            .await
            .ok()?,
    };
    tokio::task::spawn_blocking(move || crate::git::local_git_dir(&host).map(|dir| (host, dir)))
        .await
        .ok()?
}

async fn transfer(
    root: &Path,
    dir: &Path,
    channel: &mut Channel<Msg>,
    operation: Operation,
) -> bool {
    let mut command = match operation {
        Operation::Push => match crate::git::receive_pack(root, dir) {
            Some(command) => command,
            None => return false,
        },
        _ => crate::git::upload_pack(dir),
    };
    // The input half is owned by the caller, while the process's output goes
    // through a separate channel writer with SSH window flow control.
    let Ok(mut child) = command.arg(".").stdin(Stdio::piped()).spawn() else {
        return false;
    };
    let mut input = child.stdin.take().expect("Git stdin pipe");
    let mut output = child.stdout.take().expect("Git stdout pipe");
    let mut writer = channel.make_writer();
    let mut reader = channel.make_reader();
    let to_git = async {
        tokio::io::copy(&mut reader, &mut input).await?;
        input.shutdown().await
    };
    let from_git = async {
        tokio::io::copy(&mut output, &mut writer).await?;
        child.wait().await
    };
    let operation = async {
        tokio::pin!(from_git);
        tokio::select! {
            result = &mut from_git => result,
            result = to_git => { result?; from_git.await }
        }
    };
    matches!(tokio::time::timeout(Duration::from_secs(600), operation).await, Ok(Ok(status)) if status.success())
}
