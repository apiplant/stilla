//! `stilla admin`: who administers the deployment (doc 15).
//!
//! Instance administrators are the admins of the organisation of class
//! `instance` (`global_admin_role` in the platform app). Organisation classes
//! are server-owned, so the first one cannot be made through the API: this
//! command creates that organisation and adds people to it, straight in the
//! database.

use apiplant_server::AppState;
use serde_json::{Value, json};
use uuid::Uuid;

const INSTANCE_SLUG: &str = "instance";

fn table(state: &AppState, resource: &str) -> anyhow::Result<String> {
    state
        .app
        .resources
        .get(resource)
        .map(|r| format!("\"{}\"", r.table_name()))
        .ok_or_else(|| anyhow::anyhow!("the platform has no `{resource}` resource"))
}

async fn rows(state: &AppState, sql: &str, params: &[Value]) -> anyhow::Result<Vec<Value>> {
    Ok(state
        .db
        .raw_json(sql, params)
        .await?
        .as_array()
        .cloned()
        .unwrap_or_default())
}

async fn user_id(state: &AppState, email: &str) -> anyhow::Result<Uuid> {
    let users = table(state, "user")?;
    let found = rows(
        state,
        &format!("SELECT id::text AS id FROM {users} WHERE lower(email) = lower($1)"),
        &[json!(email)],
    )
    .await?;
    found
        .first()
        .and_then(|r| r["id"].as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| anyhow::anyhow!("no account with the email {email}: sign up first"))
}

/// The instance organisation, created on first use.
async fn instance_org(state: &AppState) -> anyhow::Result<Uuid> {
    let orgs = table(state, "organization")?;
    let found = rows(
        state,
        &format!("SELECT id::text AS id FROM {orgs} WHERE slug = $1"),
        &[json!(INSTANCE_SLUG)],
    )
    .await?;
    if let Some(id) = found.first().and_then(|r| r["id"].as_str()) {
        let id = Uuid::parse_str(id)?;
        state
            .db
            .raw_json(
                &format!("UPDATE {orgs} SET org_class = 'instance' WHERE id = $1::uuid"),
                &[json!(id)],
            )
            .await?;
        return Ok(id);
    }
    let id = Uuid::new_v4();
    state
        .db
        .raw_json(
            &format!(
                "INSERT INTO {orgs} (id, name, slug, org_class) \
                 VALUES ($1::uuid, 'Instance administrators', $2, 'instance')"
            ),
            &[json!(id), json!(INSTANCE_SLUG)],
        )
        .await?;
    Ok(id)
}

pub async fn grant(state: &AppState, email: &str) -> anyhow::Result<()> {
    let user = user_id(state, email).await?;
    let org = instance_org(state).await?;
    let members = table(state, "membership")?;
    let existing = rows(
        state,
        &format!(
            "SELECT id::text AS id FROM {members} \
             WHERE user_id = $1::uuid AND organization_id = $2::uuid"
        ),
        &[json!(user), json!(org)],
    )
    .await?;
    match existing.first().and_then(|r| r["id"].as_str()) {
        Some(id) => {
            state
                .db
                .raw_json(
                    &format!("UPDATE {members} SET role = 'admin' WHERE id = $1::uuid"),
                    &[json!(id)],
                )
                .await?;
        }
        None => {
            state
                .db
                .raw_json(
                    &format!(
                        "INSERT INTO {members} (id, user_id, organization_id, role) \
                         VALUES ($1::uuid, $2::uuid, $3::uuid, 'admin')"
                    ),
                    &[json!(Uuid::new_v4()), json!(user), json!(org)],
                )
                .await?;
        }
    }
    println!("{email} is an instance administrator");
    Ok(())
}

pub async fn revoke(state: &AppState, email: &str) -> anyhow::Result<()> {
    let user = user_id(state, email).await?;
    let org = instance_org(state).await?;
    let members = table(state, "membership")?;
    let roles = table(state, "membership_role")?;
    state
        .db
        .raw_json(
            &format!(
                "DELETE FROM {roles} WHERE membership_id IN (SELECT id FROM {members} \
                 WHERE user_id = $1::uuid AND organization_id = $2::uuid)"
            ),
            &[json!(user), json!(org)],
        )
        .await?;
    state
        .db
        .raw_json(
            &format!(
                "DELETE FROM {members} WHERE user_id = $1::uuid AND organization_id = $2::uuid"
            ),
            &[json!(user), json!(org)],
        )
        .await?;
    println!("{email} is no longer an instance administrator");
    Ok(())
}

pub async fn list(state: &AppState) -> anyhow::Result<()> {
    let (users, members, orgs) = (
        table(state, "user")?,
        table(state, "membership")?,
        table(state, "organization")?,
    );
    let admins = rows(
        state,
        &format!(
            "SELECT u.email FROM {users} u JOIN {members} m ON m.user_id = u.id \
             JOIN {orgs} o ON o.id = m.organization_id \
             WHERE o.org_class = 'instance' AND m.role = 'admin' ORDER BY u.email"
        ),
        &[],
    )
    .await?;
    if admins.is_empty() {
        println!("no instance administrators: `stilla admin grant <email>`");
    }
    for a in admins {
        println!("{}", a["email"].as_str().unwrap_or_default());
    }
    Ok(())
}
