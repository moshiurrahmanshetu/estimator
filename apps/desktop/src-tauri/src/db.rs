//! SQLite data access for the desktop app.
//!
//! Mirrors the web server's `db.rs` semantics. SCOPING RULE: every function
//! touching company-owned rows takes `organization_id` explicitly, sourced
//! from the in-memory session — never from client input.

use estimator_core::{new_id, now_unix, Organization, Role, User};
use sqlx::sqlite::SqlitePool;
use sqlx::Row;

/// User row including credentials — internal only.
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

const USER_COLS: &str =
    "id, organization_id, email, display_name, password_hash, role, is_active, created_at";

fn user_record_from_row(r: &sqlx::sqlite::SqliteRow) -> UserRecord {
    UserRecord {
        user: User {
            id: r.get::<String, _>("id"),
            organization_id: r.get::<String, _>("organization_id"),
            email: r.get::<String, _>("email"),
            display_name: r.get::<String, _>("display_name"),
            role: Role::parse(&r.get::<String, _>("role")).unwrap_or(Role::Viewer),
            is_active: r.get::<i64, _>("is_active") == 1,
            created_at: r.get::<i64, _>("created_at"),
        },
        password_hash: r.get::<String, _>("password_hash"),
        is_active_flag: r.get::<i64, _>("is_active"),
    }
}

fn user_from_row(r: &sqlx::sqlite::SqliteRow) -> User {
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

pub async fn organization_exists(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM organizations")
        .fetch_one(pool)
        .await?;
    Ok(count > 0)
}

pub async fn get_first_organization(
    pool: &SqlitePool,
) -> Result<Option<Organization>, sqlx::Error> {
    let row = sqlx::query("SELECT id, name, address, phone FROM organizations LIMIT 1")
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| Organization {
        id: r.get::<String, _>("id"),
        name: r.get::<String, _>("name"),
        address: r.get::<Option<String>, _>("address"),
        phone: r.get::<Option<String>, _>("phone"),
    }))
}

#[allow(clippy::too_many_arguments)]
pub async fn create_organization_with_admin(
    pool: &SqlitePool,
    org_name: &str,
    address: Option<&str>,
    phone: Option<&str>,
    recovery_key_hash: &str,
    admin_name: &str,
    admin_email: &str,
    admin_password_hash: &str,
) -> Result<(Organization, User), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let org_id = new_id();
    let now = now_unix();
    sqlx::query(
        "INSERT INTO organizations (id, name, address, phone, recovery_key_hash, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&org_id)
    .bind(org_name)
    .bind(address)
    .bind(phone)
    .bind(recovery_key_hash)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    let user_id = new_id();
    sqlx::query(
        "INSERT INTO users (id, organization_id, email, display_name, password_hash, role, is_active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&user_id)
    .bind(&org_id)
    .bind(admin_email)
    .bind(admin_name)
    .bind(admin_password_hash)
    .bind(Role::CompanyAdmin.as_str())
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((
        Organization {
            id: org_id.clone(),
            name: org_name.to_owned(),
            address: address.map(str::to_owned),
            phone: phone.map(str::to_owned),
        },
        User {
            id: user_id,
            organization_id: org_id,
            email: admin_email.to_owned(),
            display_name: admin_name.to_owned(),
            role: Role::CompanyAdmin,
            is_active: true,
            created_at: now,
        },
    ))
}

pub async fn get_organization(
    pool: &SqlitePool,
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
    pool: &SqlitePool,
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

pub async fn get_recovery_key_hash(
    pool: &SqlitePool,
    organization_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT recovery_key_hash FROM organizations WHERE id = ?")
        .bind(organization_id)
        .fetch_optional(pool)
        .await
        .map(|opt| opt.flatten())
}

pub async fn set_recovery_key_hash(
    pool: &SqlitePool,
    organization_id: &str,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE organizations SET recovery_key_hash = ?, updated_at = ? WHERE id = ?")
        .bind(hash)
        .bind(now_unix())
        .bind(organization_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn find_user_by_email(
    pool: &SqlitePool,
    email: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    let sql = format!("SELECT {USER_COLS} FROM users WHERE email = ?");
    let row = sqlx::query(&sql).bind(email).fetch_optional(pool).await?;
    Ok(row.as_ref().map(user_record_from_row))
}

pub async fn find_user_in_org(
    pool: &SqlitePool,
    organization_id: &str,
    user_id: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    let sql = format!("SELECT {USER_COLS} FROM users WHERE id = ? AND organization_id = ?");
    let row = sqlx::query(&sql)
        .bind(user_id)
        .bind(organization_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(user_record_from_row))
}

pub async fn list_users(
    pool: &SqlitePool,
    organization_id: &str,
) -> Result<Vec<User>, sqlx::Error> {
    let sql = "SELECT id, organization_id, email, display_name, role, is_active, created_at
         FROM users WHERE organization_id = ? ORDER BY email";
    let rows = sqlx::query(sql)
        .bind(organization_id)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(user_from_row).collect())
}

pub async fn count_active_company_admins(
    pool: &SqlitePool,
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
    pool: &SqlitePool,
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
    pool: &SqlitePool,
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

pub async fn update_user_role_active(
    pool: &SqlitePool,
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

pub struct AuditEntry<'a> {
    pub organization_id: Option<&'a str>,
    pub actor_user_id: Option<&'a str>,
    pub action: &'a str,
    pub target_user_id: Option<&'a str>,
    pub detail: Option<&'a str>,
}

pub async fn insert_audit(pool: &SqlitePool, entry: &AuditEntry<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_log (id, organization_id, actor_user_id, action, target_user_id, detail, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(entry.organization_id)
    .bind(entry.actor_user_id)
    .bind(entry.action)
    .bind(entry.target_user_id)
    .bind(entry.detail)
    .bind(now_unix())
    .execute(pool)
    .await?;
    Ok(())
}
