//! Tauri commands: auth, users, organization — desktop equivalent of the
//! web API. The session lives in process memory only; closing the app logs
//! out. Permission rules come from `estimator_core` and are enforced here,
//! not just in the UI.

use estimator_core::{
    generate_csrf_token, generate_recovery_key, hash_password, hash_recovery_key, is_valid_email,
    normalize_email, validate_password, verify_password, AuthStateResponse, ChangePasswordRequest,
    CreateUserRequest, LoginRequest, Organization, Permission, RecoveryResetRequest,
    RecoveryResetResult, Role, SessionInfo, SetupOrganizationRequest, SetupResult,
    UpdateOrganizationRequest, UpdateUserRequest, User,
};
use tauri::State;

use crate::db::{self, AuditEntry, UserRecord};
use crate::AppState;

fn err(message: impl Into<String>) -> String {
    message.into()
}

fn require_session(state: &AppState) -> Result<SessionInfo, String> {
    state
        .session
        .lock()
        .map_err(|_| err("session state unavailable"))?
        .clone()
        .ok_or_else(|| err("authentication required"))
}

fn require_perm(session: &SessionInfo, permission: Permission) -> Result<(), String> {
    if session.user.role.can(permission) {
        Ok(())
    } else {
        Err(err("insufficient permissions"))
    }
}

async fn audit(
    state: &AppState,
    organization_id: Option<&str>,
    actor_user_id: Option<&str>,
    action: &str,
    target_user_id: Option<&str>,
    detail: Option<&str>,
) {
    let entry = AuditEntry {
        organization_id,
        actor_user_id,
        action,
        target_user_id,
        detail,
    };
    if let Err(e) = db::insert_audit(&state.pool, &entry).await {
        tracing::warn!(error = %e, "failed to write audit log");
    }
}

fn session_from_parts(user: User, organization: Organization) -> SessionInfo {
    SessionInfo {
        user,
        organization,
        // Desktop has no CSRF surface (local IPC); a token is still issued so
        // the shared SessionInfo shape stays identical to the web.
        csrf_token: generate_csrf_token(),
    }
}

/// `GET`-equivalent: tells the UI whether to show setup, login, or the app.
async fn auth_state_inner(state: &AppState) -> Result<AuthStateResponse, String> {
    let needs_setup = !db::organization_exists(&state.pool)
        .await
        .map_err(|e| err(format!("database error: {e}")))?;
    let session = state
        .session
        .lock()
        .map_err(|_| err("session state unavailable"))?
        .clone();
    Ok(AuthStateResponse {
        needs_setup,
        session,
    })
}

/// First-run setup: create the single organization and its first
/// Company Admin. Returns the session and a one-time recovery key.
async fn setup_organization_inner(
    state: &AppState,
    req: SetupOrganizationRequest,
) -> Result<SetupResult, String> {
    if db::organization_exists(&state.pool)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
    {
        return Err(err("organization already configured"));
    }
    let org_name = req.organization_name.trim();
    if org_name.is_empty() || org_name.len() > 200 {
        return Err(err("organization name must be 1-200 characters"));
    }
    let admin_name = req.admin_name.trim();
    if admin_name.is_empty() || admin_name.len() > 200 {
        return Err(err("admin name must be 1-200 characters"));
    }
    let email = normalize_email(&req.admin_email);
    if !is_valid_email(&email) {
        return Err(err("invalid email address"));
    }
    validate_password(&req.admin_password).map_err(err)?;
    let password_hash = hash_password(&req.admin_password).map_err(err)?;

    let recovery_key = generate_recovery_key();
    let recovery_hash = hash_recovery_key(&recovery_key);

    let address = req
        .address
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let phone = req
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (organization, admin) = db::create_organization_with_admin(
        &state.pool,
        org_name,
        address,
        phone,
        &recovery_hash,
        admin_name,
        &email,
        &password_hash,
    )
    .await
    .map_err(|e| err(format!("database error: {e}")))?;

    let session = session_from_parts(admin, organization.clone());
    *state
        .session
        .lock()
        .map_err(|_| err("session state unavailable"))? = Some(session.clone());

    audit(
        state,
        Some(&organization.id),
        Some(&session.user.id),
        "setup_completed",
        None,
        None,
    )
    .await;

    Ok(SetupResult {
        session,
        recovery_key,
    })
}

/// Login against the local database; establishes the in-memory session.
async fn login_inner(state: &AppState, req: LoginRequest) -> Result<SessionInfo, String> {
    let email = normalize_email(&req.email);
    let generic = || err("invalid email or password");

    let record: UserRecord = match db::find_user_by_email(&state.pool, &email)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
    {
        Some(r) => r,
        None => {
            audit(
                state,
                None,
                None,
                "login_failed",
                None,
                Some("unknown user"),
            )
            .await;
            return Err(generic());
        }
    };

    if !record.is_active() || !verify_password(&record.password_hash, &req.password) {
        audit(
            state,
            Some(&record.user.organization_id),
            Some(&record.user.id),
            "login_failed",
            None,
            Some("bad credentials"),
        )
        .await;
        return Err(generic());
    }

    let organization = db::get_organization(&state.pool, &record.user.organization_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("organization missing"))?;

    let session = session_from_parts(record.user, organization);
    audit(
        state,
        Some(&session.user.organization_id),
        Some(&session.user.id),
        "login",
        None,
        None,
    )
    .await;
    *state
        .session
        .lock()
        .map_err(|_| err("session state unavailable"))? = Some(session.clone());
    Ok(session)
}

/// Clear the in-memory session (closing the app also logs out).
async fn logout_inner(state: &AppState) -> Result<(), String> {
    let session = state
        .session
        .lock()
        .map_err(|_| err("session state unavailable"))?
        .take();
    if let Some(s) = session {
        audit(
            state,
            Some(&s.user.organization_id),
            Some(&s.user.id),
            "logout",
            None,
            None,
        )
        .await;
    }
    Ok(())
}

/// Everyone can change their own password.
async fn change_own_password_inner(
    state: &AppState,
    req: ChangePasswordRequest,
) -> Result<(), String> {
    let session = require_session(state)?;
    require_perm(&session, Permission::ChangeOwnPassword)?;
    validate_password(&req.new_password).map_err(err)?;

    let record = db::find_user_in_org(&state.pool, &session.user.organization_id, &session.user.id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("user not found"))?;
    if !verify_password(&record.password_hash, &req.current_password) {
        return Err(err("current password is incorrect"));
    }
    let hash = hash_password(&req.new_password).map_err(err)?;
    db::update_user_password(
        &state.pool,
        &session.user.organization_id,
        &session.user.id,
        &hash,
    )
    .await
    .map_err(|e| err(format!("database error: {e}")))?;

    audit(
        state,
        Some(&session.user.organization_id),
        Some(&session.user.id),
        "password_changed",
        None,
        None,
    )
    .await;
    Ok(())
}

/// Offline password reset with the organization recovery key. Restricted to
/// Company Admin accounts; issues a fresh recovery key afterwards.
async fn reset_password_with_recovery_key_inner(
    state: &AppState,
    req: RecoveryResetRequest,
) -> Result<RecoveryResetResult, String> {
    let organization = db::get_first_organization(&state.pool)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("no organization configured"))?;

    let stored_hash = db::get_recovery_key_hash(&state.pool, &organization.id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("no recovery key is configured"))?;
    if hash_recovery_key(&req.recovery_key) != stored_hash {
        return Err(err("invalid recovery key"));
    }

    let email = normalize_email(&req.email);
    let record = db::find_user_by_email(&state.pool, &email)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .filter(|r| r.user.organization_id == organization.id)
        .ok_or_else(|| err("invalid email or recovery key"))?;
    if record.user.role != Role::CompanyAdmin {
        return Err(err("recovery key can only reset a Company Admin password"));
    }

    validate_password(&req.new_password).map_err(err)?;
    let hash = hash_password(&req.new_password).map_err(err)?;
    db::update_user_password(&state.pool, &organization.id, &record.user.id, &hash)
        .await
        .map_err(|e| err(format!("database error: {e}")))?;

    // Rotate the recovery key — the old one is now invalid.
    let new_key = generate_recovery_key();
    db::set_recovery_key_hash(&state.pool, &organization.id, &hash_recovery_key(&new_key))
        .await
        .map_err(|e| err(format!("database error: {e}")))?;

    audit(
        state,
        Some(&organization.id),
        Some(&record.user.id),
        "recovery_reset",
        Some(&record.user.id),
        None,
    )
    .await;

    // The reset ends all in-memory sessions for that user is N/A on desktop
    // (single session per app instance); if it was the current user, log out.
    {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| err("session state unavailable"))?;
        if guard
            .as_ref()
            .map(|s| s.user.id == record.user.id)
            .unwrap_or(false)
        {
            *guard = None;
        }
    }

    Ok(RecoveryResetResult {
        recovery_key: new_key,
    })
}

async fn list_users_inner(state: &AppState) -> Result<Vec<User>, String> {
    let session = require_session(state)?;
    require_perm(&session, Permission::ManageUsers)?;
    db::list_users(&state.pool, &session.user.organization_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))
}

async fn create_user_inner(state: &AppState, req: CreateUserRequest) -> Result<User, String> {
    let session = require_session(state)?;
    require_perm(&session, Permission::ManageUsers)?;

    let email = normalize_email(&req.email);
    if !is_valid_email(&email) {
        return Err(err("invalid email address"));
    }
    let display_name = req.display_name.trim();
    if display_name.is_empty() || display_name.len() > 200 {
        return Err(err("display name must be 1-200 characters"));
    }
    validate_password(&req.password).map_err(err)?;
    if db::find_user_by_email(&state.pool, &email)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .is_some()
    {
        return Err(err("a user with this email already exists"));
    }
    let hash = hash_password(&req.password).map_err(err)?;
    let user = db::insert_user(
        &state.pool,
        &session.user.organization_id,
        &email,
        display_name,
        &hash,
        req.role,
    )
    .await
    .map_err(|e| err(format!("database error: {e}")))?;

    audit(
        state,
        Some(&session.user.organization_id),
        Some(&session.user.id),
        "user_created",
        Some(&user.id),
        Some(&format!("role={}", req.role.as_str())),
    )
    .await;
    Ok(user)
}

/// Role change, enable/disable, admin password reset — same rules as web.
async fn update_user_inner(
    state: &AppState,
    user_id: String,
    req: UpdateUserRequest,
) -> Result<User, String> {
    let session = require_session(state)?;
    require_perm(&session, Permission::ManageUsers)?;

    let target = db::find_user_in_org(&state.pool, &session.user.organization_id, &user_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("user not found"))?;

    let demotes_admin = req.role.map(|r| r != Role::CompanyAdmin).unwrap_or(false)
        && target.user.role == Role::CompanyAdmin;
    let disables_admin = req.is_active == Some(false) && target.user.role == Role::CompanyAdmin;
    if (demotes_admin || disables_admin) && target.is_active() {
        let admins = db::count_active_company_admins(&state.pool, &session.user.organization_id)
            .await
            .map_err(|e| err(format!("database error: {e}")))?;
        if admins <= 1 {
            return Err(err(
                "cannot demote or disable the last active Company Admin",
            ));
        }
    }

    if let Some(pw) = &req.new_password {
        validate_password(pw).map_err(err)?;
        let hash = hash_password(pw).map_err(err)?;
        db::update_user_password(&state.pool, &session.user.organization_id, &user_id, &hash)
            .await
            .map_err(|e| err(format!("database error: {e}")))?;
    }
    db::update_user_role_active(
        &state.pool,
        &session.user.organization_id,
        &user_id,
        req.role,
        req.is_active,
    )
    .await
    .map_err(|e| err(format!("database error: {e}")))?;

    let mut detail_parts: Vec<String> = Vec::new();
    if let Some(r) = req.role {
        detail_parts.push(format!("role={}", r.as_str()));
    }
    if let Some(a) = req.is_active {
        detail_parts.push(format!("is_active={a}"));
    }
    if req.new_password.is_some() {
        detail_parts.push("password_reset".to_owned());
    }
    audit(
        state,
        Some(&session.user.organization_id),
        Some(&session.user.id),
        "user_updated",
        Some(&user_id),
        if detail_parts.is_empty() {
            None
        } else {
            Some(detail_parts.join(","))
        }
        .as_deref(),
    )
    .await;

    // Disabling or resetting ends this app's session if it belongs to the target.
    if req.is_active == Some(false) || req.new_password.is_some() {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| err("session state unavailable"))?;
        if guard
            .as_ref()
            .map(|s| s.user.id == user_id)
            .unwrap_or(false)
        {
            *guard = None;
        }
    }

    db::find_user_in_org(&state.pool, &session.user.organization_id, &user_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .map(|r| r.user)
        .ok_or_else(|| err("user not found"))
}

async fn get_organization_inner(state: &AppState) -> Result<Organization, String> {
    let session = require_session(state)?;
    db::get_organization(&state.pool, &session.user.organization_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("organization not found"))
}

async fn update_organization_inner(
    state: &AppState,
    req: UpdateOrganizationRequest,
) -> Result<Organization, String> {
    let session = require_session(state)?;
    require_perm(&session, Permission::ManageOrganization)?;

    let name = req.name.trim();
    if name.is_empty() || name.len() > 200 {
        return Err(err("organization name must be 1-200 characters"));
    }
    let address = req
        .address
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let phone = req
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    db::update_organization(
        &state.pool,
        &session.user.organization_id,
        name,
        address,
        phone,
    )
    .await
    .map_err(|e| err(format!("database error: {e}")))?;

    audit(
        state,
        Some(&session.user.organization_id),
        Some(&session.user.id),
        "org_updated",
        None,
        None,
    )
    .await;

    db::get_organization(&state.pool, &session.user.organization_id)
        .await
        .map_err(|e| err(format!("database error: {e}")))?
        .ok_or_else(|| err("organization not found"))
}

// ---------- Tauri command wrappers ----------

#[tauri::command]
pub async fn auth_state(state: State<'_, AppState>) -> Result<AuthStateResponse, String> {
    auth_state_inner(state.inner()).await
}

#[tauri::command]
pub async fn setup_organization(
    state: State<'_, AppState>,
    req: SetupOrganizationRequest,
) -> Result<SetupResult, String> {
    setup_organization_inner(state.inner(), req).await
}

#[tauri::command]
pub async fn login(state: State<'_, AppState>, req: LoginRequest) -> Result<SessionInfo, String> {
    login_inner(state.inner(), req).await
}

#[tauri::command]
pub async fn logout(state: State<'_, AppState>) -> Result<(), String> {
    logout_inner(state.inner()).await
}

#[tauri::command]
pub async fn change_own_password(
    state: State<'_, AppState>,
    req: ChangePasswordRequest,
) -> Result<(), String> {
    change_own_password_inner(state.inner(), req).await
}

#[tauri::command]
pub async fn reset_password_with_recovery_key(
    state: State<'_, AppState>,
    req: RecoveryResetRequest,
) -> Result<RecoveryResetResult, String> {
    reset_password_with_recovery_key_inner(state.inner(), req).await
}

#[tauri::command]
pub async fn list_users(state: State<'_, AppState>) -> Result<Vec<User>, String> {
    list_users_inner(state.inner()).await
}

#[tauri::command]
pub async fn create_user(
    state: State<'_, AppState>,
    req: CreateUserRequest,
) -> Result<User, String> {
    create_user_inner(state.inner(), req).await
}

#[tauri::command]
pub async fn update_user(
    state: State<'_, AppState>,
    user_id: String,
    req: UpdateUserRequest,
) -> Result<User, String> {
    update_user_inner(state.inner(), user_id, req).await
}

#[tauri::command]
pub async fn get_organization(state: State<'_, AppState>) -> Result<Organization, String> {
    get_organization_inner(state.inner()).await
}

#[tauri::command]
pub async fn update_organization(
    state: State<'_, AppState>,
    req: UpdateOrganizationRequest,
) -> Result<Organization, String> {
    update_organization_inner(state.inner(), req).await
}

/// Tauri command equivalent of the web `/api/health` endpoint.
#[tauri::command]
pub async fn system_status(
    state: tauri::State<'_, AppState>,
) -> Result<estimator_core::SystemStatus, String> {
    crate::load_status(state.inner()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{database_path, open_database, AppState};
    use estimator_core::{hash_password, verify_password, Role};
    use std::sync::Mutex;

    async fn fresh_state() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let pool = open_database(&database_path(dir.path())).await.unwrap();
        (
            dir,
            AppState {
                pool,
                app_version: "test".to_owned(),
                session: Mutex::new(None),
            },
        )
    }

    fn setup_req() -> SetupOrganizationRequest {
        SetupOrganizationRequest {
            organization_name: "Acme Engineering".to_owned(),
            address: Some("1 Main St".to_owned()),
            phone: None,
            admin_name: "Root Admin".to_owned(),
            admin_email: "Admin@Example.com".to_owned(),
            admin_password: "correct horse battery".to_owned(),
        }
    }

    fn login_req(email: &str, password: &str) -> LoginRequest {
        LoginRequest {
            email: email.to_owned(),
            password: password.to_owned(),
        }
    }

    #[tokio::test]
    async fn setup_then_login_and_auth_state() {
        let (_dir, state) = fresh_state().await;

        let st = auth_state_inner(&state).await.unwrap();
        assert!(st.needs_setup);
        assert!(st.session.is_none());

        let result = setup_organization_inner(&state, setup_req()).await.unwrap();
        assert_eq!(result.session.user.role, Role::CompanyAdmin);
        assert_eq!(result.session.user.email, "admin@example.com");
        assert_eq!(result.recovery_key.len(), 23);

        // Recovery key stored only as a hash.
        let hash = db::get_recovery_key_hash(&state.pool, &result.session.user.organization_id)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(hash, result.recovery_key);
        assert_eq!(
            hash,
            estimator_core::hash_recovery_key(&result.recovery_key)
        );

        let st = auth_state_inner(&state).await.unwrap();
        assert!(!st.needs_setup);
        assert!(st.session.is_some());

        // Second setup is rejected.
        assert!(setup_organization_inner(&state, setup_req()).await.is_err());

        logout_inner(&state).await.unwrap();
        let st = auth_state_inner(&state).await.unwrap();
        assert!(st.session.is_none());

        // Login with normalized email works; wrong password gives generic error.
        let session = login_inner(
            &state,
            login_req("ADMIN@example.com", "correct horse battery"),
        )
        .await
        .unwrap();
        assert_eq!(session.user.id, result.session.user.id);
        let err = login_inner(&state, login_req("admin@example.com", "wrong-password!!"))
            .await
            .unwrap_err();
        assert!(err.contains("invalid email or password"));
    }

    #[tokio::test]
    async fn permissions_and_last_admin_protection() {
        let (_dir, state) = fresh_state().await;
        let setup = setup_organization_inner(&state, setup_req()).await.unwrap();
        let admin_id = setup.session.user.id.clone();
        let org_id = setup.session.user.organization_id.clone();

        // A viewer cannot list users or edit the organization.
        db::insert_user(
            &state.pool,
            &org_id,
            "viewer@example.com",
            "V",
            &hash_password("viewer password 1").unwrap(),
            Role::Viewer,
        )
        .await
        .unwrap();
        login_inner(&state, login_req("viewer@example.com", "viewer password 1"))
            .await
            .unwrap();
        assert!(list_users_inner(&state).await.is_err());
        assert!(update_organization_inner(
            &state,
            UpdateOrganizationRequest {
                name: "New Name".to_owned(),
                address: None,
                phone: None,
            },
        )
        .await
        .is_err());
        // But everyone can change their own password.
        change_own_password_inner(
            &state,
            ChangePasswordRequest {
                current_password: "viewer password 1".to_owned(),
                new_password: "viewer password 2!".to_owned(),
            },
        )
        .await
        .unwrap();

        // Back to the admin session.
        logout_inner(&state).await.unwrap();
        login_inner(
            &state,
            login_req("admin@example.com", "correct horse battery"),
        )
        .await
        .unwrap();

        // Last active admin cannot be disabled or demoted.
        let err = update_user_inner(
            &state,
            admin_id.clone(),
            UpdateUserRequest {
                is_active: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("last active Company Admin"));
        let err = update_user_inner(
            &state,
            admin_id.clone(),
            UpdateUserRequest {
                role: Some(Role::Viewer),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("last active Company Admin"));

        // Admin can create a user.
        let created = create_user_inner(
            &state,
            CreateUserRequest {
                email: "eng@example.com".to_owned(),
                display_name: "Eng".to_owned(),
                role: Role::Engineer,
                password: "engineer password 1".to_owned(),
            },
        )
        .await
        .unwrap();
        assert_eq!(created.role, Role::Engineer);

        // Disabling a user blocks their login.
        update_user_inner(
            &state,
            created.id.clone(),
            UpdateUserRequest {
                is_active: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(
            login_inner(&state, login_req("eng@example.com", "engineer password 1"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn change_own_password_and_recovery_reset() {
        let (_dir, state) = fresh_state().await;
        let setup = setup_organization_inner(&state, setup_req()).await.unwrap();
        let admin_email = setup.session.user.email.clone();
        let org_id = setup.session.user.organization_id.clone();
        let key1 = setup.recovery_key.clone();

        // Change own password; old password then fails.
        change_own_password_inner(
            &state,
            ChangePasswordRequest {
                current_password: "correct horse battery".to_owned(),
                new_password: "brand new password!!".to_owned(),
            },
        )
        .await
        .unwrap();
        logout_inner(&state).await.unwrap();
        assert!(
            login_inner(&state, login_req(&admin_email, "correct horse battery"))
                .await
                .is_err()
        );
        login_inner(&state, login_req(&admin_email, "brand new password!!"))
            .await
            .unwrap();

        // Recovery-key reset: wrong key rejected; right key rotates the key.
        logout_inner(&state).await.unwrap();
        let err = reset_password_with_recovery_key_inner(
            &state,
            RecoveryResetRequest {
                email: admin_email.clone(),
                recovery_key: "AAAAA-BBBBB-CCCCC-DDDDD-EEEEE".to_owned(),
                new_password: "another password!!".to_owned(),
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("invalid recovery key"));

        let reset = reset_password_with_recovery_key_inner(
            &state,
            RecoveryResetRequest {
                email: admin_email.clone(),
                recovery_key: key1.clone(),
                new_password: "another password!!".to_owned(),
            },
        )
        .await
        .unwrap();
        assert_ne!(reset.recovery_key, key1);

        // Old key no longer works; new password does; new key is stored hashed.
        let err = reset_password_with_recovery_key_inner(
            &state,
            RecoveryResetRequest {
                email: admin_email.clone(),
                recovery_key: key1,
                new_password: "yet another password".to_owned(),
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("invalid recovery key"));
        login_inner(&state, login_req(&admin_email, "another password!!"))
            .await
            .unwrap();
        assert_eq!(
            db::get_recovery_key_hash(&state.pool, &org_id)
                .await
                .unwrap()
                .unwrap(),
            estimator_core::hash_recovery_key(&reset.recovery_key)
        );

        // Password hash in DB verifies (Argon2id round trip via core).
        let record = db::find_user_by_email(&state.pool, &admin_email)
            .await
            .unwrap()
            .unwrap();
        assert!(verify_password(&record.password_hash, "another password!!"));
        assert!(!verify_password(
            &record.password_hash,
            "brand new password!!"
        ));
    }
}
