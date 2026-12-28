//! Database access for authentication, users, organizations and audit.
//!
//! SCOPING RULE: every function that touches company-owned rows takes
//! `organization_id` explicitly. Callers must source it from the authenticated
//! session (`AuthContext`), never from client input.

use estimator_core::{new_id, now_unix, Organization, Role, User};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

/// User row including credentials — internal only, never serialized to clients.
#[derive(Debug, Clone)]
pub struct UserRecord {
    pub user: User,
    pub password_hash: String,
    pub is_active_flag: i64,
}

impl UserRecord {
    pub fn is_active(&self) -> bool {
        self.is_active_flag == 1
    }
}

pub async fn find_user_by_email(
    pool: &MySqlPool,
    email: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, organization_id, email, display_name, password_hash, role, is_active, created_at
         FROM users WHERE email = ?",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| user_record_from_row(&r)))
}

pub async fn find_user_in_org(
    pool: &MySqlPool,
    organization_id: &str,
    user_id: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, organization_id, email, display_name, password_hash, role, is_active, created_at
         FROM users WHERE id = ? AND organization_id = ?",
    )
    .bind(user_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| user_record_from_row(&r)))
}

pub async fn list_users(pool: &MySqlPool, organization_id: &str) -> Result<Vec<User>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, organization_id, email, display_name, role, is_active, created_at
         FROM users WHERE organization_id = ? ORDER BY email",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(user_from_row).collect())
}

pub async fn count_active_company_admins(
    pool: &MySqlPool,
    organization_id: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM users
         WHERE organization_id = ? AND role = 'company_admin' AND is_active = 1",
    )
    .bind(organization_id)
    .fetch_one(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_user(
    pool: &MySqlPool,
    organization_id: &str,
    email: &str,
    display_name: &str,
    password_hash: &str,
    role: Role,
) -> Result<User, sqlx::Error> {
    let id = new_id();
    let now = now_unix();
    sqlx::query(
        "INSERT INTO users (id, organization_id, email, display_name, password_hash, role, is_active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(organization_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(role.as_str())
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(User {
        id,
        organization_id: organization_id.to_owned(),
        email: email.to_owned(),
        display_name: display_name.to_owned(),
        role,
        is_active: true,
        created_at: now,
    })
}

pub async fn update_user_password(
    pool: &MySqlPool,
    organization_id: &str,
    user_id: &str,
    password_hash: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE users SET password_hash = ?, updated_at = ?
         WHERE id = ? AND organization_id = ?",
    )
    .bind(password_hash)
    .bind(now_unix())
    .bind(user_id)
    .bind(organization_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Apply role and/or active-flag changes. Returns rows affected.
pub async fn update_user_role_active(
    pool: &MySqlPool,
    organization_id: &str,
    user_id: &str,
    role: Option<Role>,
    is_active: Option<bool>,
) -> Result<u64, sqlx::Error> {
    let now = now_unix();
    let res = match (role, is_active) {
        (Some(r), Some(a)) => {
            sqlx::query(
                "UPDATE users SET role = ?, is_active = ?, updated_at = ?
                 WHERE id = ? AND organization_id = ?",
            )
            .bind(r.as_str())
            .bind(a as i64)
            .bind(now)
            .bind(user_id)
            .bind(organization_id)
            .execute(pool)
            .await?
        }
        (Some(r), None) => {
            sqlx::query(
                "UPDATE users SET role = ?, updated_at = ?
                 WHERE id = ? AND organization_id = ?",
            )
            .bind(r.as_str())
            .bind(now)
            .bind(user_id)
            .bind(organization_id)
            .execute(pool)
            .await?
        }
        (None, Some(a)) => {
            sqlx::query(
                "UPDATE users SET is_active = ?, updated_at = ?
                 WHERE id = ? AND organization_id = ?",
            )
            .bind(a as i64)
            .bind(now)
            .bind(user_id)
            .bind(organization_id)
            .execute(pool)
            .await?
        }
        (None, None) => return Ok(0),
    };
    Ok(res.rows_affected())
}

pub async fn get_organization(
    pool: &MySqlPool,
    organization_id: &str,
) -> Result<Option<Organization>, sqlx::Error> {
    let row = sqlx::query("SELECT id, name, address, phone FROM organizations WHERE id = ?")
        .bind(organization_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| Organization {
        id: r.get::<String, _>("id"),
        name: r.get::<String, _>("name"),
        address: r.get::<Option<String>, _>("address"),
        phone: r.get::<Option<String>, _>("phone"),
    }))
}

pub async fn update_organization(
    pool: &MySqlPool,
    organization_id: &str,
    name: &str,
    address: Option<&str>,
    phone: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE organizations SET name = ?, address = ?, phone = ?, updated_at = ? WHERE id = ?",
    )
    .bind(name)
    .bind(address)
    .bind(phone)
    .bind(now_unix())
    .bind(organization_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Create organization + first Company Admin atomically (CLI setup path).
#[allow(clippy::too_many_arguments)]
pub async fn create_organization_with_admin(
    pool: &MySqlPool,
    org_name: &str,
    address: Option<&str>,
    phone: Option<&str>,
    admin_name: &str,
    admin_email: &str,
    admin_password_hash: &str,
) -> Result<(Organization, User), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let org_id = new_id();
    let now = now_unix();
    sqlx::query(
        "INSERT INTO organizations (id, name, address, phone, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&org_id)
    .bind(org_name)
    .bind(address)
    .bind(phone)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let user = insert_user_tx(
        &mut *tx,
        &org_id,
        admin_email,
        admin_name,
        admin_password_hash,
        Role::CompanyAdmin,
        now,
    )
    .await?;
    tx.commit().await?;
    Ok((
        Organization {
            id: org_id,
            name: org_name.to_owned(),
            address: address.map(str::to_owned),
            phone: phone.map(str::to_owned),
        },
        user,
    ))
}

async fn insert_user_tx<'e, E>(
    executor: E,
    organization_id: &str,
    email: &str,
    display_name: &str,
    password_hash: &str,
    role: Role,
    now: i64,
) -> Result<User, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::MySql>,
{
    let id = new_id();
    sqlx::query(
        "INSERT INTO users (id, organization_id, email, display_name, password_hash, role, is_active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(organization_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(role.as_str())
    .bind(now)
    .bind(now)
    .execute(executor)
    .await?;
    Ok(User {
        id,
        organization_id: organization_id.to_owned(),
        email: email.to_owned(),
        display_name: display_name.to_owned(),
        role,
        is_active: true,
        created_at: now,
    })
}

// ---------- sessions ----------

pub struct NewSession<'a> {
    pub user_id: &'a str,
    pub organization_id: &'a str,
    pub token_hash: &'a str,
    pub csrf_token: &'a str,
    pub created_at: i64,
    pub expires_at: i64,
}

pub async fn create_session(
    pool: &MySqlPool,
    session: &NewSession<'_>,
) -> Result<String, sqlx::Error> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO sessions (id, user_id, organization_id, token_hash, csrf_token, created_at, last_activity_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(session.user_id)
    .bind(session.organization_id)
    .bind(session.token_hash)
    .bind(session.csrf_token)
    .bind(session.created_at)
    .bind(session.created_at)
    .bind(session.expires_at)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Session joined with its user and organization. Internal only.
#[derive(Debug, Clone)]
pub struct SessionRecord {
    pub session_id: String,
    pub csrf_token: String,
    pub last_activity_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
    pub user: UserRecord,
    pub organization: Organization,
}

pub async fn find_session_by_token_hash(
    pool: &MySqlPool,
    token_hash: &str,
) -> Result<Option<SessionRecord>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT s.id AS sid, s.csrf_token,
                s.last_activity_at,
                s.expires_at, s.revoked_at,
                u.id AS uid, u.organization_id AS uorg, u.email, u.display_name,
                u.password_hash, u.role, u.is_active, u.created_at AS u_created,
                o.id AS oid, o.name AS oname, o.address, o.phone
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         JOIN organizations o ON o.id = s.organization_id
         WHERE s.token_hash = ?",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| SessionRecord {
        session_id: r.get::<String, _>("sid"),
        csrf_token: r.get::<String, _>("csrf_token"),
        last_activity_at: r.get::<i64, _>("last_activity_at"),
        expires_at: r.get::<i64, _>("expires_at"),
        revoked_at: r.get::<Option<i64>, _>("revoked_at"),
        user: UserRecord {
            user: User {
                id: r.get::<String, _>("uid"),
                organization_id: r.get::<String, _>("uorg"),
                email: r.get::<String, _>("email"),
                display_name: r.get::<String, _>("display_name"),
                role: Role::parse(&r.get::<String, _>("role")).unwrap_or(Role::Viewer),
                is_active: r.get::<i64, _>("is_active") == 1,
                created_at: r.get::<i64, _>("u_created"),
            },
            password_hash: r.get::<String, _>("password_hash"),
            is_active_flag: r.get::<i64, _>("is_active"),
        },
        organization: Organization {
            id: r.get::<String, _>("oid"),
            name: r.get::<String, _>("oname"),
            address: r.get::<Option<String>, _>("address"),
            phone: r.get::<Option<String>, _>("phone"),
        },
    }))
}

pub async fn touch_session(
    pool: &MySqlPool,
    session_id: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET last_activity_at = ? WHERE id = ?")
        .bind(now)
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn revoke_session(
    pool: &MySqlPool,
    session_id: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
        .bind(now)
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Revoke every session for a user, optionally keeping one (e.g. the caller's).
pub async fn revoke_user_sessions(
    pool: &MySqlPool,
    user_id: &str,
    keep_session_id: Option<&str>,
    now: i64,
) -> Result<u64, sqlx::Error> {
    let res = match keep_session_id {
        Some(keep) => {
            sqlx::query(
                "UPDATE sessions SET revoked_at = ?
                 WHERE user_id = ? AND revoked_at IS NULL AND id <> ?",
            )
            .bind(now)
            .bind(user_id)
            .bind(keep)
            .execute(pool)
            .await?
        }
        None => {
            sqlx::query(
                "UPDATE sessions SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL",
            )
            .bind(now)
            .bind(user_id)
            .execute(pool)
            .await?
        }
    };
    Ok(res.rows_affected())
}

// ---------- audit ----------

pub struct AuditEntry<'a> {
    pub organization_id: Option<&'a str>,
    pub actor_user_id: Option<&'a str>,
    pub action: &'a str,
    pub target_user_id: Option<&'a str>,
    pub detail: Option<&'a str>,
    pub ip_address: Option<&'a str>,
}

pub async fn insert_audit(pool: &MySqlPool, entry: &AuditEntry<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_log (id, organization_id, actor_user_id, action, target_user_id, detail, ip_address, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(entry.organization_id)
    .bind(entry.actor_user_id)
    .bind(entry.action)
    .bind(entry.target_user_id)
    .bind(entry.detail)
    .bind(entry.ip_address)
    .bind(now_unix())
    .execute(pool)
    .await?;
    Ok(())
}

fn user_record_from_row(r: &sqlx::mysql::MySqlRow) -> UserRecord {
    UserRecord {
        user: user_from_row(r),
        password_hash: r.get::<String, _>("password_hash"),
        is_active_flag: r.get::<i64, _>("is_active"),
    }
}

fn user_from_row(r: &sqlx::mysql::MySqlRow) -> User {
    User {
        id: r.get::<String, _>("id"),
        organization_id: r.get::<String, _>("organization_id"),
        email: r.get::<String, _>("email"),
        display_name: r.get::<String, _>("display_name"),
        role: Role::parse(&r.get::<String, _>("role")).unwrap_or(Role::Viewer),
        is_active: r.get::<i64, _>("is_active") == 1,
        created_at: r.get::<i64, _>("created_at"),
    }
}
