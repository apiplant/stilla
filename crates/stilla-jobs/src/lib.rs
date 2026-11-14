//! The background job queue (doc 01, 04): durable, in Postgres, claimed with
//! `FOR UPDATE SKIP LOCKED` so any number of workers (and processes) share
//! it. A handler is registered per job kind; a failing job is retried with
//! backoff, and after the last attempt kept as `failed` with its error.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use stilla_db::StillaDb;
use tokio::sync::Notify;
use uuid::Uuid;

const MAX_ATTEMPTS: i64 = 5;
const IDLE_POLL: Duration = Duration::from_secs(2);

/// One job, as a handler sees it.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: i64,
    pub org: Option<Uuid>,
    pub kind: String,
    pub payload: Value,
    pub attempts: i64,
}

pub type JobFuture = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>>;
pub type Handler = Arc<dyn Fn(Job) -> JobFuture + Send + Sync>;

/// What to queue.
#[derive(Debug, Clone, Default)]
pub struct NewJob {
    pub org: Option<Uuid>,
    pub kind: String,
    pub payload: Value,
    /// While a job with this key is queued, another is not added.
    pub dedupe: Option<String>,
    /// Run no sooner than this from now.
    pub delay: Option<Duration>,
}

impl NewJob {
    pub fn new(kind: &str, payload: Value) -> NewJob {
        NewJob {
            kind: kind.into(),
            payload,
            ..NewJob::default()
        }
    }

    pub fn org(mut self, org: Uuid) -> NewJob {
        self.org = Some(org);
        self
    }

    pub fn dedupe(mut self, key: impl Into<String>) -> NewJob {
        self.dedupe = Some(key.into());
        self
    }

    pub fn delay(mut self, delay: Duration) -> NewJob {
        self.delay = Some(delay);
        self
    }
}

#[derive(Clone)]
pub struct Jobs {
    db: StillaDb,
    handlers: Arc<std::sync::RwLock<HashMap<String, Handler>>>,
    wake: Arc<Notify>,
}

impl Jobs {
    pub fn new(db: StillaDb) -> Jobs {
        Jobs {
            db,
            handlers: Arc::default(),
            wake: Arc::new(Notify::new()),
        }
    }

    /// Handle every job of `kind` with `handler`.
    pub fn register<F, Fut>(&self, kind: &str, handler: F)
    where
        F: Fn(Job) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
    {
        let handler: Handler = Arc::new(move |job| Box::pin(handler(job)));
        self.handlers
            .write()
            .expect("job handlers lock")
            .insert(kind.into(), handler);
    }

    /// Queue a job. Returns `false` when an identical one (same dedupe key)
    /// was already waiting.
    pub async fn enqueue(&self, job: NewJob) -> stilla_core::Result<bool> {
        let delay_ms = job.delay.map(|d| d.as_millis() as i64).unwrap_or(0);
        let added = self
            .db
            .execute(
                "INSERT INTO stilla_jobs (organization_id, kind, payload, dedupe_key, run_after) \
                 VALUES ($1::uuid, $2, $3::jsonb, $4, now() + ($5::bigint * interval '1 millisecond')) \
                 ON CONFLICT (dedupe_key) WHERE state = 'queued' AND dedupe_key IS NOT NULL DO NOTHING",
                &[
                    json!(job.org),
                    json!(job.kind),
                    job.payload,
                    json!(job.dedupe),
                    json!(delay_ms),
                ],
            )
            .await?;
        if added > 0 && delay_ms == 0 {
            self.wake.notify_waiters();
        }
        Ok(added > 0)
    }

    /// Claim the next ready job, if any.
    async fn claim(&self) -> stilla_core::Result<Option<Job>> {
        let kinds: Vec<String> = self
            .handlers
            .read()
            .expect("job handlers lock")
            .keys()
            .cloned()
            .collect();
        let rows = self
            .db
            .query(
                "UPDATE stilla_jobs SET state = 'running', attempts = attempts + 1, updated_at = now() \
                 WHERE id = (SELECT id FROM stilla_jobs \
                             WHERE state = 'queued' AND run_after <= now() \
                               AND kind = ANY(SELECT jsonb_array_elements_text($1::jsonb)) \
                             ORDER BY run_after, id FOR UPDATE SKIP LOCKED LIMIT 1) \
                 RETURNING id, organization_id::text AS org, kind, payload, attempts",
                &[json!(kinds)],
            )
            .await?;
        Ok(rows.into_iter().next().map(|r| Job {
            id: r["id"].as_i64().unwrap_or_default(),
            org: r["org"].as_str().and_then(|s| Uuid::parse_str(s).ok()),
            kind: r["kind"].as_str().unwrap_or_default().to_string(),
            payload: r["payload"].clone(),
            attempts: r["attempts"].as_i64().unwrap_or(1),
        }))
    }

    async fn finish(&self, job: &Job, result: anyhow::Result<()>) {
        let outcome = match result {
            // Done jobs are not kept: the queue is work, not history.
            Ok(()) => {
                self.db
                    .execute(
                        "DELETE FROM stilla_jobs WHERE id = $1::bigint",
                        &[json!(job.id)],
                    )
                    .await
            }
            Err(e) if job.attempts < MAX_ATTEMPTS => {
                let backoff = 2i64.pow(job.attempts as u32) * 1000;
                tracing::warn!(id = job.id, kind = job.kind, attempt = job.attempts, error = %format!("{e:#}"), "job failed; will retry");
                self.db
                    .execute(
                        "UPDATE stilla_jobs SET state = 'queued', error = $2, updated_at = now(), \
                         run_after = now() + ($3::bigint * interval '1 millisecond') WHERE id = $1::bigint",
                        &[json!(job.id), json!(format!("{e:#}")), json!(backoff)],
                    )
                    .await
            }
            Err(e) => {
                tracing::error!(id = job.id, kind = job.kind, error = %format!("{e:#}"), "job failed for good");
                self.db
                    .execute(
                        "UPDATE stilla_jobs SET state = 'failed', error = $2, updated_at = now() \
                         WHERE id = $1::bigint",
                        &[json!(job.id), json!(format!("{e:#}"))],
                    )
                    .await
            }
        };
        if let Err(e) = outcome {
            tracing::error!(id = job.id, error = %e, "could not record a job's outcome");
        }
    }

    /// Run one job if one is ready. `true` when one ran.
    pub async fn run_one(&self) -> bool {
        let job = match self.claim().await {
            Ok(Some(job)) => job,
            Ok(None) => return false,
            Err(e) => {
                tracing::error!(error = %e, "could not claim a job");
                return false;
            }
        };
        let handler = self
            .handlers
            .read()
            .expect("job handlers lock")
            .get(&job.kind)
            .cloned();
        let result = match handler {
            Some(h) => {
                // A panicking handler fails its job, not the worker.
                match tokio::spawn(h(job.clone())).await {
                    Ok(r) => r,
                    Err(e) => Err(anyhow::anyhow!("the job panicked: {e}")),
                }
            }
            None => Err(anyhow::anyhow!("no handler for {}", job.kind)),
        };
        self.finish(&job, result).await;
        true
    }

    /// Start `workers` workers. Jobs left `running` by a process that died
    /// are queued again first. Two processes that overlapped can leave two
    /// `running` rows with one dedupe key (the index only covers `queued`),
    /// so the older duplicates go before anything is queued again.
    pub async fn start(&self, workers: usize) -> stilla_core::Result<()> {
        self.db
            .execute(
                "DELETE FROM stilla_jobs a USING stilla_jobs b \
                 WHERE a.state = 'running' AND b.state = 'running' \
                   AND a.dedupe_key IS NOT NULL AND a.dedupe_key = b.dedupe_key \
                   AND a.id < b.id",
                &[],
            )
            .await?;
        self.db
            .execute(
                "UPDATE stilla_jobs SET state = 'queued' WHERE state = 'running'",
                &[],
            )
            .await?;
        for _ in 0..workers.max(1) {
            let jobs = self.clone();
            tokio::spawn(async move {
                loop {
                    if jobs.run_one().await {
                        continue;
                    }
                    tokio::select! {
                        _ = jobs.wake.notified() => {}
                        _ = tokio::time::sleep(IDLE_POLL) => {}
                    }
                }
            });
        }
        Ok(())
    }

    /// Jobs waiting or failed, by kind (for the admin view and tests).
    pub async fn pending(&self) -> stilla_core::Result<Vec<Value>> {
        self.db
            .query(
                "SELECT kind, state, count(*)::bigint AS n FROM stilla_jobs GROUP BY kind, state ORDER BY kind",
                &[],
            )
            .await
    }
}
