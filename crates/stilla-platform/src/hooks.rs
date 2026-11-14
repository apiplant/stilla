//! The organisation hooks (doc 15), registered with apiplant's
//! `Platform::on`: they keep each organisation's workspace directory in step
//! with the organisation.

use std::sync::Arc;

use apiplant_server::{HookCall, HookEvent, HookOutcome, Platform};
use serde_json::Value;
use uuid::Uuid;

use crate::{Stilla, is_safe_slug};

fn org_id(row: &Value) -> Option<Uuid> {
    row.get("id")?
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
}

fn slug(row: &Value) -> Option<&str> {
    row.get("slug")?.as_str()
}

/// Refuse a slug that cannot name a directory. A missing slug is fine (the
/// workspace is named after the id).
fn check_slug(call: &HookCall) -> HookOutcome {
    match slug(&call.payload) {
        Some(s) if !is_safe_slug(s) => HookOutcome::Abort {
            status: 422,
            message: "slug must be lower-case letters, digits and dashes (at most 63), \
                      not starting with a dash"
                .into(),
        },
        _ => HookOutcome::Continue,
    }
}

/// Log, but never fail the request: the organisation row is already
/// written, and the workspace is reconciled on its next use.
fn report(what: &str, org: Option<Uuid>, result: stilla_core::Result<()>) -> HookOutcome {
    if let Err(e) = result {
        tracing::error!(?org, error = %e, "{what}");
    }
    HookOutcome::Continue
}

pub fn register(platform: &mut Platform, stilla: Arc<Stilla>) -> anyhow::Result<()> {
    // Sign-up closed by the instance admin (M4.5): refuse new accounts made
    // by nobody signed in, which is both password registration and a first
    // sign-in with OAuth. Accounts an admin creates still go through.
    let q = stilla.files.quota.clone();
    platform.on("user", HookEvent::BeforeCreate, move |call| {
        let q = q.clone();
        Box::pin(async move {
            if call.context["authenticated"].as_bool() == Some(true)
                || q.settings().await.signup_open
            {
                HookOutcome::Continue
            } else {
                HookOutcome::Abort {
                    status: 403,
                    message:
                        "sign-up is closed on this server: ask its administrator for an account"
                            .into(),
                }
            }
        })
    })?;
    platform.on("organization", HookEvent::BeforeCreate, |call| {
        Box::pin(async move { check_slug(&call) })
    })?;
    platform.on("organization", HookEvent::BeforeUpdate, |call| {
        Box::pin(async move { check_slug(&call) })
    })?;

    let s = stilla.clone();
    platform.on("organization", HookEvent::AfterCreate, move |call| {
        let s = s.clone();
        Box::pin(async move {
            let org = org_id(&call.payload);
            let result = match org {
                Some(org) => s.workspaces.provision(org, slug(&call.payload)).await,
                None => Ok(()),
            };
            report("could not provision the workspace", org, result)
        })
    })?;

    let s = stilla.clone();
    platform.on("organization", HookEvent::AfterUpdate, move |call| {
        let s = s.clone();
        Box::pin(async move {
            let org = org_id(&call.payload);
            let result = match org {
                Some(org) => s.workspaces.renamed(org, slug(&call.payload)).await,
                None => Ok(()),
            };
            report("could not rename the workspace", org, result)
        })
    })?;

    let s = stilla;
    platform.on("organization", HookEvent::AfterDelete, move |call| {
        let s = s.clone();
        Box::pin(async move {
            // The deleted row, or failing that the id in the URL.
            let org = org_id(&call.payload).or_else(|| {
                call.context["record_id"]
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
            });
            let result = match org {
                Some(org) => s.workspaces.removed(org).await,
                None => Ok(()),
            };
            report("could not set the workspace aside", org, result)
        })
    })?;
    Ok(())
}
