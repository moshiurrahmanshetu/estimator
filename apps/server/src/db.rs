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
    let row = sqlx::query(
        "SELECT id, name, address, phone, currency_code FROM organizations WHERE id = ?",
    )
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| Organization {
        id: r.get::<String, _>("id"),
        name: r.get::<String, _>("name"),
        address: r.get::<Option<String>, _>("address"),
        phone: r.get::<Option<String>, _>("phone"),
        currency_code: r.get::<String, _>("currency_code"),
    }))
}

pub async fn update_organization(
    pool: &MySqlPool,
    organization_id: &str,
    name: &str,
    address: Option<&str>,
    phone: Option<&str>,
    currency_code: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE organizations SET name = ?, address = ?, phone = ?, currency_code = ?, updated_at = ? WHERE id = ?",
    )
    .bind(name)
    .bind(address)
    .bind(phone)
    .bind(currency_code)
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
            currency_code: "BDT".to_owned(),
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
                o.id AS oid, o.name AS oname, o.address, o.phone, o.currency_code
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
            currency_code: r.get::<String, _>("currency_code"),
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

// ---------- clients (Phase 3) ----------

use estimator_core::{
    format_scaled_decimal, parse_scaled_decimal, AreaUnit, Client, ClientValues, DashboardSummary,
    Project, ProjectStatus, ProjectType, ProjectValues,
};

const CLIENT_COLUMNS: &str =
    "id, organization_id, name, company, phone, email, address, notes, is_archived, version, created_at, updated_at";

fn client_from_row(r: &sqlx::mysql::MySqlRow) -> Client {
    Client {
        id: r.get::<String, _>("id"),
        organization_id: r.get::<String, _>("organization_id"),
        name: r.get::<String, _>("name"),
        company: r.get::<Option<String>, _>("company"),
        phone: r.get::<Option<String>, _>("phone"),
        email: r.get::<Option<String>, _>("email"),
        address: r.get::<Option<String>, _>("address"),
        notes: r.get::<Option<String>, _>("notes"),
        is_archived: r.get::<i64, _>("is_archived") == 1,
        version: r.get::<i64, _>("version"),
        created_at: r.get::<i64, _>("created_at"),
        updated_at: r.get::<i64, _>("updated_at"),
    }
}

/// List clients in an organization. `search` matches name/company/phone/email.
pub async fn list_clients(
    pool: &MySqlPool,
    organization_id: &str,
    search: Option<&str>,
    include_archived: bool,
) -> Result<Vec<Client>, sqlx::Error> {
    let like = search.map(|s| format!("%{}%", escape_like(s)));
    let rows = sqlx::query(&format!(
        "SELECT {CLIENT_COLUMNS} FROM clients
         WHERE organization_id = ?
           AND (? = 1 OR is_archived = 0)
           AND (? IS NULL OR name LIKE ? OR company LIKE ? OR phone LIKE ? OR email LIKE ?)
         ORDER BY name, id"
    ))
    .bind(organization_id)
    .bind(include_archived as i64)
    .bind(search)
    .bind(&like)
    .bind(&like)
    .bind(&like)
    .bind(&like)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(client_from_row).collect())
}

pub async fn get_client(
    pool: &MySqlPool,
    organization_id: &str,
    client_id: &str,
) -> Result<Option<Client>, sqlx::Error> {
    let row = sqlx::query(&format!(
        "SELECT {CLIENT_COLUMNS} FROM clients WHERE id = ? AND organization_id = ?"
    ))
    .bind(client_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(client_from_row))
}

/// Whether a client exists in the organization (archived or not).
pub async fn client_in_org(
    pool: &MySqlPool,
    organization_id: &str,
    client_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM clients WHERE id = ? AND organization_id = ?",
    )
    .bind(client_id)
    .bind(organization_id)
    .fetch_one(pool)
    .await
    .map(|c| c > 0)
}

pub async fn insert_client(
    pool: &MySqlPool,
    organization_id: &str,
    v: &ClientValues,
) -> Result<Client, sqlx::Error> {
    let id = new_id();
    let now = now_unix();
    sqlx::query(
        "INSERT INTO clients (id, organization_id, name, company, phone, email, address, notes, is_archived, version, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, 1, ?, ?)",
    )
    .bind(&id)
    .bind(organization_id)
    .bind(&v.name)
    .bind(&v.company)
    .bind(&v.phone)
    .bind(&v.email)
    .bind(&v.address)
    .bind(&v.notes)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    get_client(pool, organization_id, &id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)
}

/// Update a client guarded by optimistic-lock `version`.
/// Returns Ok(None) when the version is stale or the row is missing.
pub async fn update_client(
    pool: &MySqlPool,
    organization_id: &str,
    client_id: &str,
    version: i64,
    v: &ClientValues,
) -> Result<Option<Client>, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE clients SET name = ?, company = ?, phone = ?, email = ?, address = ?, notes = ?,
            version = version + 1, updated_at = ?
         WHERE id = ? AND organization_id = ? AND version = ?",
    )
    .bind(&v.name)
    .bind(&v.company)
    .bind(&v.phone)
    .bind(&v.email)
    .bind(&v.address)
    .bind(&v.notes)
    .bind(now_unix())
    .bind(client_id)
    .bind(organization_id)
    .bind(version)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_client(pool, organization_id, client_id).await
}

pub async fn set_client_archived(
    pool: &MySqlPool,
    organization_id: &str,
    client_id: &str,
    archived: bool,
) -> Result<Option<Client>, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE clients SET is_archived = ?, version = version + 1, updated_at = ?
         WHERE id = ? AND organization_id = ?",
    )
    .bind(archived as i64)
    .bind(now_unix())
    .bind(client_id)
    .bind(organization_id)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_client(pool, organization_id, client_id).await
}

// ---------- projects (Phase 3) ----------

/// DECIMAL columns are read via CAST(... AS CHAR) and parsed back into
/// scaled minor units — no floating point anywhere in the pipeline.
const PROJECT_COLUMNS: &str = "p.id, p.organization_id, p.code, p.name, p.client_id,
    c.name AS client_name, p.location, p.project_type, p.building_type, p.floors,
    CAST(p.land_area AS CHAR) AS land_area, p.land_unit,
    CAST(p.construction_area AS CHAR) AS construction_area, p.construction_unit,
    p.start_date, p.expected_end_date, p.status,
    CAST(p.estimated_budget AS CHAR) AS estimated_budget,
    p.notes, p.is_archived, p.version, p.created_at, p.updated_at";

const PROJECT_FROM: &str =
    "FROM projects p LEFT JOIN clients c ON c.id = p.client_id AND c.organization_id = p.organization_id";

fn dec_minor(value: Option<String>) -> Option<i64> {
    value.and_then(|s| parse_scaled_decimal(&s).ok())
}

fn project_from_row(r: &sqlx::mysql::MySqlRow) -> Project {
    Project {
        id: r.get::<String, _>("id"),
        organization_id: r.get::<String, _>("organization_id"),
        code: r.get::<String, _>("code"),
        name: r.get::<String, _>("name"),
        client_id: r.get::<Option<String>, _>("client_id"),
        client_name: r.get::<Option<String>, _>("client_name"),
        location: r.get::<Option<String>, _>("location"),
        project_type: ProjectType::parse(&r.get::<String, _>("project_type"))
            .unwrap_or(ProjectType::Other),
        building_type: r.get::<Option<String>, _>("building_type"),
        floors: r.get::<Option<i64>, _>("floors"),
        land_area: dec_minor(r.get::<Option<String>, _>("land_area")),
        land_unit: r
            .get::<Option<String>, _>("land_unit")
            .and_then(|u| AreaUnit::parse(&u)),
        construction_area: dec_minor(r.get::<Option<String>, _>("construction_area")),
        construction_unit: r
            .get::<Option<String>, _>("construction_unit")
            .and_then(|u| AreaUnit::parse(&u)),
        start_date: r.get::<Option<String>, _>("start_date"),
        expected_end_date: r.get::<Option<String>, _>("expected_end_date"),
        status: ProjectStatus::parse(&r.get::<String, _>("status"))
            .unwrap_or(ProjectStatus::Planning),
        estimated_budget: dec_minor(r.get::<Option<String>, _>("estimated_budget")),
        notes: r.get::<Option<String>, _>("notes"),
        is_archived: r.get::<i64, _>("is_archived") == 1,
        version: r.get::<i64, _>("version"),
        created_at: r.get::<i64, _>("created_at"),
        updated_at: r.get::<i64, _>("updated_at"),
    }
}

/// Whitelisted sort columns for the project list (never raw user input).
pub fn project_sort_column(sort: Option<&str>) -> &'static str {
    match sort {
        Some("name") => "p.name",
        Some("code") => "p.code",
        Some("status") => "p.status",
        Some("project_type") => "p.project_type",
        Some("start_date") => "p.start_date",
        Some("estimated_budget") => "p.estimated_budget",
        Some("created_at") => "p.created_at",
        // default: most recently updated first
        _ => "p.updated_at",
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn list_projects(
    pool: &MySqlPool,
    organization_id: &str,
    search: Option<&str>,
    status: Option<ProjectStatus>,
    project_type: Option<ProjectType>,
    include_archived: bool,
    sort_column: &str,
    descending: bool,
    page: i64,
    page_size: i64,
) -> Result<(Vec<Project>, i64), sqlx::Error> {
    let like = search.map(|s| format!("%{}%", escape_like(s)));
    let status_str = status.map(|s| s.as_str().to_owned());
    let type_str = project_type.map(|t| t.as_str().to_owned());
    let offset = (page.max(1) - 1) * page_size;
    let direction = if descending { "DESC" } else { "ASC" };

    let where_clause = "WHERE p.organization_id = ?
           AND (? = 1 OR p.is_archived = 0)
           AND (? IS NULL OR p.status = ?)
           AND (? IS NULL OR p.project_type = ?)
           AND (? IS NULL OR p.code LIKE ? OR p.name LIKE ? OR p.location LIKE ?)";

    let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {PROJECT_FROM} {where_clause}"))
        .bind(organization_id)
        .bind(include_archived as i64)
        .bind(&status_str)
        .bind(&status_str)
        .bind(&type_str)
        .bind(&type_str)
        .bind(search)
        .bind(&like)
        .bind(&like)
        .bind(&like)
        .fetch_one(pool)
        .await?;

    let rows = sqlx::query(&format!(
        "SELECT {PROJECT_COLUMNS} {PROJECT_FROM} {where_clause}
         ORDER BY {sort_column} {direction}, p.id {direction}
         LIMIT ? OFFSET ?"
    ))
    .bind(organization_id)
    .bind(include_archived as i64)
    .bind(&status_str)
    .bind(&status_str)
    .bind(&type_str)
    .bind(&type_str)
    .bind(search)
    .bind(&like)
    .bind(&like)
    .bind(&like)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok((rows.iter().map(project_from_row).collect(), total))
}

pub async fn get_project(
    pool: &MySqlPool,
    organization_id: &str,
    project_id: &str,
) -> Result<Option<Project>, sqlx::Error> {
    let row = sqlx::query(&format!(
        "SELECT {PROJECT_COLUMNS} {PROJECT_FROM} WHERE p.id = ? AND p.organization_id = ?"
    ))
    .bind(project_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(project_from_row))
}

/// Whether a project code is already used in the organization.
pub async fn project_code_taken(
    pool: &MySqlPool,
    organization_id: &str,
    code: &str,
    exclude_id: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let count: i64 =
        match exclude_id {
            Some(ex) => sqlx::query_scalar(
                "SELECT COUNT(*) FROM projects WHERE organization_id = ? AND code = ? AND id <> ?",
            )
            .bind(organization_id)
            .bind(code)
            .bind(ex)
            .fetch_one(pool)
            .await?,
            None => {
                sqlx::query_scalar(
                    "SELECT COUNT(*) FROM projects WHERE organization_id = ? AND code = ?",
                )
                .bind(organization_id)
                .bind(code)
                .fetch_one(pool)
                .await?
            }
        };
    Ok(count > 0)
}

/// DECIMAL columns accept a decimal string; scaled minor units -> "1234.56".
fn dec_str(value: Option<i64>) -> Option<String> {
    value.map(format_scaled_decimal)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_project(
    pool: &MySqlPool,
    organization_id: &str,
    v: &ProjectValues,
) -> Result<Project, sqlx::Error> {
    let id = new_id();
    let now = now_unix();
    sqlx::query(
        "INSERT INTO projects (id, organization_id, code, name, client_id, location, project_type,
            building_type, floors, land_area, land_unit, construction_area, construction_unit,
            start_date, expected_end_date, status, estimated_budget, notes,
            is_archived, version, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, 1, ?, ?)",
    )
    .bind(&id)
    .bind(organization_id)
    .bind(&v.code)
    .bind(&v.name)
    .bind(&v.client_id)
    .bind(&v.location)
    .bind(v.project_type.as_str())
    .bind(&v.building_type)
    .bind(v.floors)
    .bind(dec_str(v.land_area))
    .bind(v.land_unit.map(|u| u.as_str()))
    .bind(dec_str(v.construction_area))
    .bind(v.construction_unit.map(|u| u.as_str()))
    .bind(&v.start_date)
    .bind(&v.expected_end_date)
    .bind(v.status.as_str())
    .bind(dec_str(v.estimated_budget))
    .bind(&v.notes)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    get_project(pool, organization_id, &id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)
}

/// Update a project guarded by optimistic-lock `version`.
/// Returns Ok(None) when the version is stale or the row is missing.
pub async fn update_project(
    pool: &MySqlPool,
    organization_id: &str,
    project_id: &str,
    version: i64,
    v: &ProjectValues,
) -> Result<Option<Project>, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE projects SET code = ?, name = ?, client_id = ?, location = ?, project_type = ?,
            building_type = ?, floors = ?,
            land_area = ?, land_unit = ?, construction_area = ?, construction_unit = ?,
            start_date = ?, expected_end_date = ?, status = ?, estimated_budget = ?, notes = ?,
            version = version + 1, updated_at = ?
         WHERE id = ? AND organization_id = ? AND version = ?",
    )
    .bind(&v.code)
    .bind(&v.name)
    .bind(&v.client_id)
    .bind(&v.location)
    .bind(v.project_type.as_str())
    .bind(&v.building_type)
    .bind(v.floors)
    .bind(v.land_area.map(format_scaled_decimal))
    .bind(v.land_unit.map(|u| u.as_str()))
    .bind(v.construction_area.map(format_scaled_decimal))
    .bind(v.construction_unit.map(|u| u.as_str()))
    .bind(&v.start_date)
    .bind(&v.expected_end_date)
    .bind(v.status.as_str())
    .bind(v.estimated_budget.map(format_scaled_decimal))
    .bind(&v.notes)
    .bind(now_unix())
    .bind(project_id)
    .bind(organization_id)
    .bind(version)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_project(pool, organization_id, project_id).await
}

pub async fn set_project_archived(
    pool: &MySqlPool,
    organization_id: &str,
    project_id: &str,
    archived: bool,
) -> Result<Option<Project>, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE projects SET is_archived = ?, version = version + 1, updated_at = ?
         WHERE id = ? AND organization_id = ?",
    )
    .bind(archived as i64)
    .bind(now_unix())
    .bind(project_id)
    .bind(organization_id)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_project(pool, organization_id, project_id).await
}

// ---------- dashboard (Phase 3) ----------

pub async fn dashboard_summary(
    pool: &MySqlPool,
    organization_id: &str,
) -> Result<DashboardSummary, sqlx::Error> {
    let org = get_organization(pool, organization_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;

    let (total_projects, active_projects, completed_projects): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(*),
            CAST(COALESCE(SUM(CASE WHEN status NOT IN ('completed','cancelled') THEN 1 ELSE 0 END),0) AS SIGNED),
            CAST(COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END),0) AS SIGNED)
         FROM projects WHERE organization_id = ? AND is_archived = 0",
    )
    .bind(organization_id)
    .fetch_one(pool)
    .await?;

    let budget_raw: Option<String> = sqlx::query_scalar(
        "SELECT CAST(SUM(estimated_budget) AS CHAR) FROM projects
         WHERE organization_id = ? AND is_archived = 0",
    )
    .bind(organization_id)
    .fetch_one(pool)
    .await?;

    let recent_rows = sqlx::query(&format!(
        "SELECT {PROJECT_COLUMNS} {PROJECT_FROM}
         WHERE p.organization_id = ? AND p.is_archived = 0
         ORDER BY p.updated_at DESC, p.id DESC LIMIT 5"
    ))
    .bind(organization_id)
    .fetch_all(pool)
    .await?;

    Ok(DashboardSummary {
        total_projects,
        active_projects,
        completed_projects,
        total_budget: dec_minor(budget_raw).unwrap_or(0),
        recent_projects: recent_rows.iter().map(project_from_row).collect(),
        currency_code: org.currency_code,
    })
}

/// Escape LIKE wildcards in user-supplied search text (MySQL `\` escape).
fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
