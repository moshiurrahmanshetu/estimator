//! Axum web server for the estimator product.
//!
//! `estimator-server`            — run the HTTP API
//! `estimator-server create-org` — interactive CLI: create an organization and
//!                               its first Company Admin (password is prompted,
//!                               never taken as an argument).

mod auth;
mod clients;
mod dashboard;
mod db;
mod error;
mod org;
mod projects;
mod ratelimit;
mod state;
mod users;

use std::io::Write;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::{routing::get, Router};
use estimator_core::{hash_password, validate_password, DatabaseEngine, Platform, SystemStatus};
use sqlx::mysql::MySqlPoolOptions;
use state::AppState;
use tracing_subscriber::EnvFilter;

use crate::error::AppResult;
use crate::ratelimit::LoginLimiter;

/// Migrations embedded at compile time from `migrations/mysql/`.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations/mysql");

#[tokio::main]
async fn main() -> AppResult<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let command = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "serve".to_owned());
    match command.as_str() {
        "serve" | "--serve" => serve().await,
        "create-org" => create_org().await,
        other => {
            eprintln!("unknown command: {other}");
            eprintln!("usage: estimator-server [serve|create-org]");
            std::process::exit(2);
        }
    }
}

async fn database_url() -> AppResult<String> {
    std::env::var("DATABASE_URL").map_err(|_| {
        error::AppError::Config("DATABASE_URL is not set; see .env.example".to_owned())
    })
}

async fn connect_pool() -> AppResult<sqlx::mysql::MySqlPool> {
    let url = database_url().await?;
    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&url)
        .await
        .map_err(|e| error::AppError::Database(e.to_string()))?;
    MIGRATOR.run(&pool).await.map_err(|e| {
        error::AppError::Migration(format!("failed to apply MySQL migrations: {e}"))
    })?;
    tracing::info!("database migrations applied");
    Ok(pool)
}

fn env_i64(name: &str, default: i64) -> i64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

async fn serve() -> AppResult<()> {
    let pool = connect_pool().await?;

    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let secure_cookies = std::env::var("SESSION_SECURE")
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);

    let limiter = Arc::new(LoginLimiter::new(
        env_i64("LOGIN_MAX_ATTEMPTS", 5).max(1) as u32,
        Duration::from_secs((env_i64("LOGIN_WINDOW_MINUTES", 10) * 60).max(1) as u64),
        Duration::from_secs((env_i64("LOGIN_LOCKOUT_MINUTES", 15) * 60).max(1) as u64),
    ));

    let state = AppState {
        pool,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        secure_cookies,
        session_idle_secs: env_i64("SESSION_IDLE_MINUTES", 30) * 60,
        session_absolute_secs: env_i64("SESSION_ABSOLUTE_HOURS", 12) * 3600,
        login_limiter: limiter,
    };

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", axum::routing::post(auth::login))
        .route("/api/auth/logout", axum::routing::post(auth::logout))
        .route("/api/auth/session", get(auth::session))
        .route(
            "/api/auth/change-password",
            axum::routing::post(auth::change_password),
        )
        .route(
            "/api/users",
            get(users::list_users).post(users::create_user),
        )
        .route("/api/users/{id}", axum::routing::patch(users::update_user))
        .route(
            "/api/org",
            get(org::get_organization).patch(org::update_organization),
        )
        .route(
            "/api/clients",
            get(clients::list_clients).post(clients::create_client),
        )
        .route(
            "/api/clients/{id}",
            get(clients::get_client).patch(clients::update_client),
        )
        .route(
            "/api/clients/{id}/archive",
            axum::routing::post(clients::archive_client),
        )
        .route(
            "/api/clients/{id}/restore",
            axum::routing::post(clients::restore_client),
        )
        .route(
            "/api/projects",
            get(projects::list_projects).post(projects::create_project),
        )
        .route(
            "/api/projects/{id}",
            get(projects::get_project).patch(projects::update_project),
        )
        .route(
            "/api/projects/{id}/archive",
            axum::routing::post(projects::archive_project),
        )
        .route(
            "/api/projects/{id}/restore",
            axum::routing::post(projects::restore_project),
        )
        .route("/api/dashboard", get(dashboard::dashboard))
        .with_state(state);

    let addr = SocketAddr::new(
        host.parse()
            .map_err(|_| error::AppError::Config("HOST is not a valid IP address".to_owned()))?,
        port,
    );
    tracing::info!(%addr, "estimator server listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

/// Interactive prompt on stdout/stdin. Returns trimmed input.
fn prompt(label: &str) -> AppResult<String> {
    print!("{label}: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

/// `estimator-server create-org` — create org + first Company Admin.
/// The password is read interactively (hidden) and never appears in args/logs.
async fn create_org() -> AppResult<()> {
    let pool = connect_pool().await?;

    println!("Create a new organization (first Company Admin will be created).\n");
    let org_name = prompt("Organization name")?;
    if org_name.is_empty() {
        return Err(error::AppError::Config(
            "organization name is required".to_owned(),
        ));
    }
    let address = prompt("Address (optional, Enter to skip)")?;
    let phone = prompt("Phone (optional, Enter to skip)")?;
    let admin_name = prompt("Admin display name")?;
    if admin_name.is_empty() {
        return Err(error::AppError::Config("admin name is required".to_owned()));
    }
    let admin_email = prompt("Admin email")?;
    if !estimator_core::validation::is_valid_email(&admin_email) {
        return Err(error::AppError::Config("invalid email address".to_owned()));
    }
    if db::find_user_by_email(
        &pool,
        &estimator_core::validation::normalize_email(&admin_email),
    )
    .await?
    .is_some()
    {
        return Err(error::AppError::Config(
            "a user with this email already exists".to_owned(),
        ));
    }

    let password = rpassword::prompt_password("Admin password (min 12 chars): ")?;
    let password2 = rpassword::prompt_password("Confirm password: ")?;
    if password != password2 {
        return Err(error::AppError::Config("passwords do not match".to_owned()));
    }
    validate_password(&password).map_err(error::AppError::Config)?;
    let hash = hash_password(&password).map_err(error::AppError::Database)?;

    let (org, admin) = db::create_organization_with_admin(
        &pool,
        &org_name,
        (!address.is_empty()).then_some(address.as_str()),
        (!phone.is_empty()).then_some(phone.as_str()),
        &admin_name,
        &estimator_core::validation::normalize_email(&admin_email),
        &hash,
    )
    .await?;

    println!("\nOrganization created.");
    println!("  name:      {}", org.name);
    println!("  admin:     {} <{}>", admin.display_name, admin.email);
    println!("  created:   unix {}", admin.created_at);
    println!("Sign in at the web UI with the admin email and the password you entered.");
    Ok(())
}

/// `GET /api/health` — returns [`SystemStatus`] or 503 when the database is
/// unreachable or the schema cannot be read.
async fn health(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> Result<
    axum::Json<SystemStatus>,
    (
        axum::http::StatusCode,
        axum::Json<estimator_core::HealthError>,
    ),
> {
    match load_status(&state).await {
        Ok(status) => Ok(axum::Json(status)),
        Err(message) => Err((
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(estimator_core::HealthError {
                error: "database_unavailable".to_owned(),
                message,
            }),
        )),
    }
}

/// Probe the database and assemble the status payload.
async fn load_status(state: &AppState) -> Result<SystemStatus, String> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT meta_key, meta_value FROM app_meta ORDER BY meta_key",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| format!("database query failed: {e}"))?;

    let schema_version = estimator_core::schema_version_from_rows(
        rows.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    );

    Ok(SystemStatus {
        app_version: state.app_version.clone(),
        core_version: estimator_core::CORE_VERSION.to_owned(),
        platform: Platform::Web,
        database_engine: DatabaseEngine::MySql,
        connection_state: estimator_core::ConnectionState::Connected,
        schema_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_database_url() -> String {
        std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "mysql://estimator:estimator@127.0.0.1:3307/estimator".to_owned())
    }

    async fn test_pool() -> sqlx::mysql::MySqlPool {
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&test_database_url())
            .await
            .expect("test database must be reachable");
        MIGRATOR.run(&pool).await.expect("migrations apply");
        pool
    }

    fn state(pool: sqlx::mysql::MySqlPool) -> AppState {
        AppState {
            pool,
            app_version: "0.0.0-test".to_owned(),
            secure_cookies: false,
            session_idle_secs: 1800,
            session_absolute_secs: 43200,
            login_limiter: Arc::new(LoginLimiter::new(
                5,
                Duration::from_secs(600),
                Duration::from_secs(900),
            )),
        }
    }

    fn test_app(state: AppState) -> Router {
        Router::new()
            .route("/api/health", get(health))
            .route("/api/auth/login", axum::routing::post(auth::login))
            .route("/api/auth/logout", axum::routing::post(auth::logout))
            .route("/api/auth/session", get(auth::session))
            .route(
                "/api/auth/change-password",
                axum::routing::post(auth::change_password),
            )
            .route(
                "/api/users",
                get(users::list_users).post(users::create_user),
            )
            .route("/api/users/{id}", axum::routing::patch(users::update_user))
            .route(
                "/api/org",
                get(org::get_organization).patch(org::update_organization),
            )
            .route(
                "/api/clients",
                get(clients::list_clients).post(clients::create_client),
            )
            .route(
                "/api/clients/{id}",
                get(clients::get_client).patch(clients::update_client),
            )
            .route(
                "/api/clients/{id}/archive",
                axum::routing::post(clients::archive_client),
            )
            .route(
                "/api/clients/{id}/restore",
                axum::routing::post(clients::restore_client),
            )
            .route(
                "/api/projects",
                get(projects::list_projects).post(projects::create_project),
            )
            .route(
                "/api/projects/{id}",
                get(projects::get_project).patch(projects::update_project),
            )
            .route(
                "/api/projects/{id}/archive",
                axum::routing::post(projects::archive_project),
            )
            .route(
                "/api/projects/{id}/restore",
                axum::routing::post(projects::restore_project),
            )
            .route("/api/dashboard", get(dashboard::dashboard))
            .with_state(state)
    }

    async fn call_health(state: AppState) -> (axum::http::StatusCode, serde_json::Value) {
        let response = test_app(state)
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn health_returns_status_when_database_is_up() {
        let pool = test_pool().await;
        let (status, body) = call_health(state(pool)).await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(body["platform"], "web");
        assert_eq!(body["database_engine"], "mysql");
        assert_eq!(body["connection_state"], "connected");
        assert_eq!(body["schema_version"], "3");
        assert!(body["app_version"].is_string());
        assert!(body["core_version"].is_string());
    }

    #[tokio::test]
    async fn health_returns_503_when_database_is_down() {
        // Port 1 is never a MySQL listener, so the pool fails on first use.
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy("mysql://estimator:estimator@127.0.0.1:1/estimator")
            .unwrap();
        let (status, body) = call_health(state(pool)).await;
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "database_unavailable");
        assert!(body["message"].as_str().unwrap().contains("database"));
    }

    // ---------- Phase 2: auth / users / org integration tests ----------

    use axum::http::{header, HeaderMap, Method, StatusCode};
    use estimator_core::{hash_password, Role, SessionInfo};
    use serde_json::{json, Value};

    /// Unique suffix so tests can share the dev database without collisions.
    fn uniq() -> String {
        estimator_core::new_id()
    }

    async fn make_org(
        pool: &sqlx::mysql::MySqlPool,
        tag: &str,
    ) -> (estimator_core::Organization, estimator_core::User, String) {
        let password = format!("test password {tag}");
        let (org, admin) = db::create_organization_with_admin(
            pool,
            &format!("Org {tag}"),
            None,
            None,
            &format!("Admin {tag}"),
            &format!("admin-{tag}@example.com"),
            &hash_password(&password).unwrap(),
        )
        .await
        .unwrap();
        (org, admin, password)
    }

    async fn raw_request(
        app: &Router,
        method: Method,
        uri: &str,
        body: Option<Value>,
        cookie: Option<&str>,
        csrf: Option<&str>,
    ) -> (StatusCode, HeaderMap, Value) {
        let label = format!("{method} {uri}");
        let mut builder = Request::builder().method(method).uri(uri);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        if let Some(t) = csrf {
            builder = builder.header("x-csrf-token", t);
        }
        let body_bytes = body
            .map(|b| serde_json::to_vec(&b).unwrap())
            .unwrap_or_default();
        let response = app
            .clone()
            .oneshot(builder.body(Body::from(body_bytes)).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|e| panic!("non-JSON response for {label} (status {status}): {e}"))
        };
        (status, headers, value)
    }

    /// Cookie header value + CSRF token extracted from a login response.
    fn session_from_login(headers: &HeaderMap, body: &Value) -> (String, String) {
        let set_cookie = headers
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap();
        let token = set_cookie
            .split(';')
            .next()
            .unwrap()
            .strip_prefix("estimator_session=")
            .unwrap()
            .to_owned();
        let csrf = body["csrf_token"].as_str().unwrap().to_owned();
        (token, csrf)
    }

    async fn login(app: &Router, email: &str, password: &str) -> (StatusCode, HeaderMap, Value) {
        raw_request(
            app,
            Method::POST,
            "/api/auth/login",
            Some(json!({"email": email, "password": password})),
            None,
            None,
        )
        .await
    }

    fn auth_app(pool: sqlx::mysql::MySqlPool, max_attempts: u32) -> Router {
        test_app(AppState {
            pool,
            app_version: "0.0.0-test".to_owned(),
            secure_cookies: false,
            session_idle_secs: 1800,
            session_absolute_secs: 43200,
            login_limiter: Arc::new(LoginLimiter::new(
                max_attempts,
                Duration::from_secs(600),
                Duration::from_secs(900),
            )),
        })
    }

    #[tokio::test]
    async fn login_success_sets_cookie_and_returns_session() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 5);

        let (status, headers, body) =
            login(&app, &format!("admin-{tag}@example.com"), &password).await;
        assert_eq!(status, StatusCode::OK);
        let session: SessionInfo = serde_json::from_value(body).unwrap();
        assert_eq!(session.user.role, Role::CompanyAdmin);
        assert!(!session.csrf_token.is_empty());

        let set_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        assert!(!set_cookie.contains("Secure")); // secure_cookies=false in tests
        assert!(set_cookie.contains("estimator_session="));

        // Session endpoint works with the cookie.
        let (token, _csrf) = session_from_login(
            &headers,
            &serde_json::json!({"csrf_token": session.csrf_token}),
        );
        let cookie = format!("estimator_session={token}");
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["user"]["email"], format!("admin-{tag}@example.com"));
    }

    #[tokio::test]
    async fn login_failures_are_generic_and_audited() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, admin, _password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 100);
        let email = format!("admin-{tag}@example.com");

        // Unknown user and wrong password produce identical errors.
        let (s1, _h1, b1) = login(
            &app,
            &format!("nobody-{tag}@example.com"),
            "whatever password",
        )
        .await;
        let (s2, _h2, b2) = login(&app, &email, "wrong password here").await;
        assert_eq!(s1, StatusCode::UNAUTHORIZED);
        assert_eq!(s2, StatusCode::UNAUTHORIZED);
        assert_eq!(b1, b2);
        assert_eq!(b1["error"], "unauthorized");

        // Failed login is audited.
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'login_failed' AND actor_user_id = ?",
        )
        .bind(&admin.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(count >= 1);
    }

    #[tokio::test]
    async fn login_rate_limit_locks_after_max_attempts() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 2);
        let email = format!("admin-{tag}@example.com");

        for _ in 0..2 {
            let (s, _h, _b) = login(&app, &email, "bad password value").await;
            assert_eq!(s, StatusCode::UNAUTHORIZED);
        }
        // Third attempt is rejected by the limiter before credential checks —
        // even with the correct password.
        let (s, _h, b) = login(&app, &email, &password).await;
        assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(b["error"], "rate_limited");
    }

    #[tokio::test]
    async fn csrf_token_required_for_mutations() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 5);
        let email = format!("admin-{tag}@example.com");

        let (status, headers, body) = login(&app, &email, &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // Mutation without CSRF header → 403.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/users",
            Some(json!({"email":"x@example.com","display_name":"X","role":"viewer","password":"long enough password"})),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN);
        assert_eq!(b["error"], "forbidden");

        // Wrong CSRF token → 403.
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            "/api/users",
            Some(json!({"email":"x@example.com","display_name":"X","role":"viewer","password":"long enough password"})),
            Some(&cookie),
            Some("wrong-token"),
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN);

        // Correct CSRF token → success.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/users",
            Some(json!({"email":format!("ok-{tag}@example.com"),"display_name":"OK","role":"viewer","password":"long enough password"})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        assert_eq!(b["role"], "viewer");
    }

    #[tokio::test]
    async fn idle_session_expiry_and_logout_revocation() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 5);
        let email = format!("admin-{tag}@example.com");

        let (status, headers, body) = login(&app, &email, &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, _csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");
        let token_hash = estimator_core::hash_session_token(&token);

        // Force the session idle-expired.
        sqlx::query("UPDATE sessions SET last_activity_at = 1 WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(&pool)
            .await
            .unwrap();
        let (s, _h, _b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);

        // Fresh login, then logout revokes it.
        let (status, headers, body) = login(&app, &email, &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            "/api/auth/logout",
            None,
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let (s, _h, _b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn organization_isolation_blocks_cross_org_access() {
        let pool = test_pool().await;
        let tag = uniq();
        let (org_a, _admin_a, pass_a) = make_org(&pool, &format!("{tag}-a")).await;
        let (org_b, _admin_b, _pass_b) = make_org(&pool, &format!("{tag}-b")).await;

        // A viewer in org B whose id admin A will try to guess.
        let viewer_b = db::insert_user(
            &pool,
            &org_b.id,
            &format!("viewer-{tag}@example.com"),
            "B Viewer",
            &hash_password("viewer password 1").unwrap(),
            Role::Viewer,
        )
        .await
        .unwrap();

        let app = auth_app(pool.clone(), 5);
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}-a@example.com"), &pass_a).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // User list contains only org A users.
        let (s, _h, b) =
            raw_request(&app, Method::GET, "/api/users", None, Some(&cookie), None).await;
        assert_eq!(s, StatusCode::OK);
        let users = b.as_array().unwrap();
        assert!(users.iter().all(|u| u["organization_id"] == org_a.id));
        assert!(users.iter().all(|u| u["organization_id"] != org_b.id));

        // PATCH on org B's user id → 404 (not found within caller's org).
        let (s, _h, _b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/users/{}", viewer_b.id),
            Some(json!({"is_active": false})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND);

        // Org profile is org A's.
        let (s, _h, b) =
            raw_request(&app, Method::GET, "/api/org", None, Some(&cookie), None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["id"], org_a.id);
        assert_eq!(b["name"], format!("Org {tag}-a"));

        // Org B's user is untouched.
        let record = db::find_user_in_org(&pool, &org_b.id, &viewer_b.id)
            .await
            .unwrap()
            .unwrap();
        assert!(record.is_active());
    }

    #[tokio::test]
    async fn last_company_admin_cannot_be_demoted_or_disabled() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 5);
        let email = format!("admin-{tag}@example.com");

        let (status, headers, body) = login(&app, &email, &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        for req in [
            json!({"is_active": false}),
            json!({"role": "viewer"}),
            json!({"role": "engineer", "is_active": false}),
        ] {
            let (s, _h, b) = raw_request(
                &app,
                Method::PATCH,
                &format!("/api/users/{}", admin.id),
                Some(req),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            assert_eq!(s, StatusCode::CONFLICT, "body: {b}");
        }

        // With a second active admin, demotion of the first is allowed.
        let admin2 = db::insert_user(
            &pool,
            &admin.organization_id,
            &format!("admin2-{tag}@example.com"),
            "Admin 2",
            &hash_password("second admin pass").unwrap(),
            Role::CompanyAdmin,
        )
        .await
        .unwrap();
        let (s, _h, b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/users/{}", admin.id),
            Some(json!({"role": "engineer"})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        assert_eq!(b["role"], "engineer");
        let _ = admin2;
    }

    #[tokio::test]
    async fn non_admin_forbidden_and_own_password_change_works() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, _pass) = make_org(&pool, &tag).await;
        let viewer = db::insert_user(
            &pool,
            &_org.id,
            &format!("viewer-{tag}@example.com"),
            "Viewer",
            &hash_password("viewer password 1").unwrap(),
            Role::Viewer,
        )
        .await
        .unwrap();
        let app = auth_app(pool.clone(), 5);

        let (status, headers, body) = login(
            &app,
            &format!("viewer-{tag}@example.com"),
            "viewer password 1",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // Admin-only endpoints reject the viewer.
        for (method, uri, payload) in [
            (Method::GET, "/api/users".to_owned(), None),
            (
                Method::POST,
                "/api/users".to_owned(),
                Some(
                    json!({"email":"z@example.com","display_name":"Z","role":"viewer","password":"long enough password"}),
                ),
            ),
            (
                Method::PATCH,
                "/api/org".to_owned(),
                Some(json!({"name":"Hijacked"})),
            ),
        ] {
            let (s, _h, _b) =
                raw_request(&app, method, &uri, payload, Some(&cookie), Some(&csrf)).await;
            assert_eq!(s, StatusCode::FORBIDDEN, "{uri}");
        }

        // Own password change is allowed for every role.
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            "/api/auth/change-password",
            Some(
                json!({"current_password":"viewer password 1","new_password":"viewer password 2!"}),
            ),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);

        // Old password fails, new one works.
        let (s, _h, _b) = login(
            &app,
            &format!("viewer-{tag}@example.com"),
            "viewer password 1",
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        let (s, _h, _b) = login(
            &app,
            &format!("viewer-{tag}@example.com"),
            "viewer password 2!",
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let _ = viewer;
    }

    #[tokio::test]
    async fn password_change_and_disable_revoke_other_sessions() {
        let pool = test_pool().await;
        let tag = uniq();
        let (org, _admin, _pass) = make_org(&pool, &tag).await;
        let user = db::insert_user(
            &pool,
            &org.id,
            &format!("multi-{tag}@example.com"),
            "Multi",
            &hash_password("multi password 1").unwrap(),
            Role::Engineer,
        )
        .await
        .unwrap();
        let app = auth_app(pool.clone(), 5);
        let email = format!("multi-{tag}@example.com");

        // Two concurrent sessions for the same user.
        let (s1, h1, b1) = login(&app, &email, "multi password 1").await;
        assert_eq!(s1, StatusCode::OK);
        let (s2, h2, _b2) = login(&app, &email, "multi password 1").await;
        assert_eq!(s2, StatusCode::OK);
        let (t1, c1) = session_from_login(&h1, &b1);
        let (t2, _c2) = session_from_login(&h2, &_b2);
        let cookie1 = format!("estimator_session={t1}");
        let cookie2 = format!("estimator_session={t2}");

        // Change password via session 1 → session 2 dies, session 1 survives.
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            "/api/auth/change-password",
            Some(json!({"current_password":"multi password 1","new_password":"multi password 2!"})),
            Some(&cookie1),
            Some(&c1),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let (s, _h, _b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie2),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        let (s, _h, _b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie1),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);

        // The user can log in again with the new password.
        let (s, h, b) = login(&app, &email, "multi password 2!").await;
        assert_eq!(s, StatusCode::OK);
        let (t3, _c3) = session_from_login(&h, &b);
        let cookie3 = format!("estimator_session={t3}");

        // Disable via direct db (admin path covered elsewhere).
        db::update_user_role_active(&pool, &user.organization_id, &user.id, None, Some(false))
            .await
            .unwrap();
        let (s, _h, _b) = raw_request(
            &app,
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie3),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }

    /// Phase 1 → Phase 2 upgrade: a database at schema version 1 must migrate
    /// cleanly to 2 and keep its data.
    #[tokio::test]
    async fn migration_0001_to_0002_upgrade_preserves_data() {
        let root_password =
            std::env::var("MYSQL_ROOT_PASSWORD").unwrap_or_else(|_| "rootpassword".to_owned());
        let port = std::env::var("MYSQL_PORT").unwrap_or_else(|_| "3307".to_owned());
        let admin_url = format!("mysql://root:{root_password}@127.0.0.1:{port}/mysql");
        let scratch = "estimator_upgrade_test";

        let admin = MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&admin_url)
            .await
            .expect("root connection for scratch db");
        sqlx::query(&format!("DROP DATABASE IF EXISTS {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        sqlx::query(&format!("CREATE DATABASE {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;

        let url = format!("mysql://root:{root_password}@127.0.0.1:{port}/{scratch}");
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();

        // Apply ONLY migration v1, exactly as Phase 1 would have.
        let mig1 = MIGRATOR.iter().find(|m| m.version == 1).unwrap().clone();
        for stmt in mig1.sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            sqlx::query(stmt).execute(&pool).await.unwrap();
        }
        // Phase-1 data that must survive the upgrade.
        sqlx::query("INSERT INTO app_meta (meta_key, meta_value) VALUES ('marker', 'keep-me')")
            .execute(&pool)
            .await
            .unwrap();
        // Bookkeeping row so sqlx sees v1 as already applied.
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
                version BIGINT PRIMARY KEY,
                description TEXT NOT NULL,
                installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                success BOOLEAN NOT NULL,
                checksum BLOB NOT NULL,
                execution_time BIGINT NOT NULL
            )",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (1, ?, TRUE, ?, 0)",
        )
        .bind(mig1.description.as_ref())
        .bind(mig1.checksum.as_ref())
        .execute(&pool)
        .await
        .unwrap();

        // Pre-upgrade state check.
        let v: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'schema_version'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, "1");

        // Run the real migrator: 0002 and 0003 apply.
        MIGRATOR.run(&pool).await.unwrap();

        let v: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'schema_version'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, "3");
        let marker: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'marker'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(marker, "keep-me");
        for table in [
            "organizations",
            "users",
            "sessions",
            "audit_log",
            "clients",
            "projects",
        ] {
            let n: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM information_schema.tables
                 WHERE table_schema = ? AND table_name = ?",
            )
            .bind(scratch)
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }

        pool.close().await;
        let admin = MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&admin_url)
            .await
            .unwrap();
        sqlx::query(&format!("DROP DATABASE IF EXISTS {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    // ---------- Phase 3: clients / projects / dashboard ----------

    /// Log in as a freshly created user with the given role; returns
    /// (cookie, csrf) for authenticated requests.
    async fn login_as(
        app: &Router,
        pool: &sqlx::mysql::MySqlPool,
        org_id: &str,
        tag: &str,
        role: Role,
        password: &str,
    ) -> (String, String) {
        let email = format!("{role:?}-{tag}@example.com")
            .to_lowercase()
            .replace('_', "-");
        db::insert_user(
            pool,
            org_id,
            &email,
            &format!("{role:?} {tag}"),
            &hash_password(password).unwrap(),
            role,
        )
        .await
        .unwrap();
        let (status, headers, body) = login(app, &email, password).await;
        assert_eq!(status, StatusCode::OK, "login as {role:?}: {body}");
        let (token, csrf) = session_from_login(&headers, &body);
        (format!("estimator_session={token}"), csrf)
    }

    fn client_payload(name: &str) -> Value {
        json!({
            "name": name,
            "company": "Acme Ltd",
            "phone": "+8801700000000",
            "email": "contact@acme.example",
            "address": "1 Road",
            "notes": "note"
        })
    }

    fn project_payload(code: &str, name: &str) -> Value {
        json!({
            "code": code,
            "name": name,
            "project_type": "residential",
            "status": "planning",
            "estimated_budget": "1500000.75",
            "land_area": "1200.5",
            "land_unit": "sq_m",
            "construction_area": "5000",
            "construction_unit": "sq_ft",
            "start_date": "2026-01-01",
            "expected_end_date": "2026-12-31"
        })
    }

    #[tokio::test]
    async fn clients_crud_validation_and_archive_restore() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 100);
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}@example.com"), &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // Validation: missing name + bad email -> 422 with field errors.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/clients",
            Some(json!({"name":"  ","email":"not-an-email"})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "body: {b}");
        assert_eq!(b["error"], "validation_error");
        let fields = b["fields"].as_array().unwrap();
        assert!(fields.iter().any(|f| f["field"] == "name"));
        assert!(fields.iter().any(|f| f["field"] == "email"));

        // Create.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/clients",
            Some(client_payload(&format!("Client {tag}"))),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let client_id = b["id"].as_str().unwrap().to_owned();
        assert_eq!(b["version"], 1);
        assert_eq!(b["name"], format!("Client {tag}"));

        // List + search.
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/clients?search=acme.example",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b.as_array().unwrap().len(), 1);
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/clients?search=zzz-no-match",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(b.as_array().unwrap().len(), 0);

        // Edit with correct version.
        let (s, _h, b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/clients/{client_id}"),
            Some(json!({
                "name": "Renamed Client",
                "company": null, "phone": null, "email": null,
                "address": null, "notes": null, "version": 1
            })),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        assert_eq!(b["name"], "Renamed Client");
        assert_eq!(b["version"], 2);

        // Stale edit -> 409.
        let (s, _h, b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/clients/{client_id}"),
            Some(json!({"name":"Stale","version":1})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::CONFLICT, "body: {b}");

        // Archive hides from default list; restore brings it back.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            &format!("/api/clients/{client_id}/archive"),
            Some(json!({})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["is_archived"], true);
        let (s, _h, b) =
            raw_request(&app, Method::GET, "/api/clients", None, Some(&cookie), None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b.as_array().unwrap().len(), 0);
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            &format!("/api/clients/{client_id}/restore"),
            Some(json!({})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);

        // Audit rows exist for create/edit/archive/restore.
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM audit_log WHERE action IN
             ('client_created','client_updated','client_archived','client_restored')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(n >= 4, "expected >=4 client audit rows, got {n}");
    }

    #[tokio::test]
    async fn projects_decimal_round_trip_filters_and_pagination() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 100);
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}@example.com"), &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // Client for the project.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/clients",
            Some(client_payload(&format!("PC {tag}"))),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let client_id = b["id"].as_str().unwrap().to_owned();

        // Create project with decimal strings.
        let mut payload = project_payload(&format!("P-{tag}"), &format!("Proj {tag}"));
        payload["client_id"] = json!(client_id);
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(payload.clone()),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let project_id = b["id"].as_str().unwrap().to_owned();
        // DECIMAL round-trip: "1500000.75" -> 150000075 minor units.
        assert_eq!(b["estimated_budget"], 150000075);
        assert_eq!(b["land_area"], 120050);
        assert_eq!(b["land_unit"], "sq_m");
        assert_eq!(b["construction_area"], 500000);
        assert_eq!(b["construction_unit"], "sq_ft");
        assert_eq!(b["client_name"], format!("PC {tag}"));

        // Duplicate code in same org -> 409.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(payload),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::CONFLICT, "body: {b}");

        // Validation: end before start -> 422 with field error.
        let mut bad = project_payload(&format!("P2-{tag}"), "Bad");
        bad["start_date"] = json!("2026-05-01");
        bad["expected_end_date"] = json!("2026-04-01");
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(bad),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "body: {b}");
        assert!(b["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "expected_end_date"));

        // Filters: status + type + search.
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects?status=planning&project_type=residential&search=Proj",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["total"], 1);
        assert_eq!(b["items"][0]["id"], project_id);
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects?status=completed",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(b["total"], 0);

        // Pagination: page_size=1 over >=2 projects.
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(project_payload(
                &format!("P3-{tag}"),
                &format!("Proj2 {tag}"),
            )),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects?page=1&page_size=1&sort=created_at&order=asc",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["total"], 2);
        assert_eq!(b["items"].as_array().unwrap().len(), 1);
        let first_id = b["items"][0]["id"].clone();
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects?page=2&page_size=1&sort=created_at&order=asc",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(b["items"].as_array().unwrap().len(), 1);
        assert_ne!(b["items"][0]["id"], first_id);

        // GET detail + archive/restore.
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            &format!("/api/projects/{project_id}"),
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["estimated_budget"], 150000075);
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            &format!("/api/projects/{project_id}/archive"),
            Some(json!({})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        // Archived projects excluded by default.
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects?include_archived=true",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(b["total"], 2);
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            &format!("/api/projects/{project_id}/restore"),
            Some(json!({})),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK);

        // Audit rows for project lifecycle.
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM audit_log WHERE action IN
             ('project_created','project_updated','project_archived','project_restored')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(n >= 3, "expected >=3 project audit rows, got {n}");
    }

    #[tokio::test]
    async fn project_stale_edit_is_rejected() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 100);
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}@example.com"), &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(project_payload(&format!("S-{tag}"), "Stale")),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let id = b["id"].as_str().unwrap().to_owned();
        assert_eq!(b["version"], 1);

        // First update succeeds -> version 2.
        let mut upd = project_payload(&format!("S-{tag}"), "Stale v2");
        upd["version"] = json!(1);
        let (s, _h, b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/projects/{id}"),
            Some(upd),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        assert_eq!(b["version"], 2);
        assert_eq!(b["name"], "Stale v2");

        // Replaying with the old version -> 409, data not overwritten.
        let mut stale = project_payload(&format!("S-{tag}"), "Hacked");
        stale["version"] = json!(1);
        let (s, _h, b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/projects/{id}"),
            Some(stale),
            Some(&cookie),
            Some(&csrf),
        )
        .await;
        assert_eq!(s, StatusCode::CONFLICT, "body: {b}");
        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            &format!("/api/projects/{id}"),
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b["name"], "Stale v2");
        assert_eq!(b["version"], 2);
    }

    #[tokio::test]
    async fn cross_org_isolation_for_clients_and_projects() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org_a, _admin_a, pass_a) = make_org(&pool, &format!("{tag}-a")).await;
        let (_org_b, _admin_b, pass_b) = make_org(&pool, &format!("{tag}-b")).await;
        let app = auth_app(pool.clone(), 100);

        // Admin A creates a client and a project.
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}-a@example.com"), &pass_a).await;
        assert_eq!(status, StatusCode::OK);
        let (token_a, csrf_a) = session_from_login(&headers, &body);
        let cookie_a = format!("estimator_session={token_a}");
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/clients",
            Some(client_payload(&format!("A-client {tag}"))),
            Some(&cookie_a),
            Some(&csrf_a),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let client_a = b["id"].as_str().unwrap().to_owned();
        let mut proj_a = project_payload(&format!("A-{tag}"), "A project");
        proj_a["client_id"] = json!(client_a);
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(proj_a),
            Some(&cookie_a),
            Some(&csrf_a),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let project_a = b["id"].as_str().unwrap().to_owned();

        // Admin B cannot see or touch org A's rows by guessing ids.
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}-b@example.com"), &pass_b).await;
        assert_eq!(status, StatusCode::OK);
        let (token_b, csrf_b) = session_from_login(&headers, &body);
        let cookie_b = format!("estimator_session={token_b}");

        for uri in [
            format!("/api/clients/{client_a}"),
            format!("/api/projects/{project_a}"),
        ] {
            let (s, _h, _b) =
                raw_request(&app, Method::GET, &uri, None, Some(&cookie_b), None).await;
            assert_eq!(s, StatusCode::NOT_FOUND, "{uri}");
        }
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/clients",
            None,
            Some(&cookie_b),
            None,
        )
        .await;
        assert!(b.as_array().unwrap().is_empty());
        let (_s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/projects",
            None,
            Some(&cookie_b),
            None,
        )
        .await;
        assert_eq!(b["total"], 0);

        // PATCH/DELETE-equivalent on org A's ids -> 404 as well.
        let mut foreign_edit = project_payload("ZZZ", "foreign");
        foreign_edit["version"] = json!(1);
        let (s, _h, _b) = raw_request(
            &app,
            Method::PATCH,
            &format!("/api/projects/{project_a}"),
            Some(foreign_edit),
            Some(&cookie_b),
            Some(&csrf_b),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _h, _b) = raw_request(
            &app,
            Method::POST,
            &format!("/api/projects/{project_a}/archive"),
            Some(json!({})),
            Some(&cookie_b),
            Some(&csrf_b),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND);

        // Org B cannot attach org A's client to its own project.
        let mut proj_b = project_payload(&format!("B-{tag}"), "B project");
        proj_b["client_id"] = json!(client_a);
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(proj_b),
            Some(&cookie_b),
            Some(&csrf_b),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "body: {b}");
        assert!(b["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "client_id"));

        // Same project code is allowed in a different org.
        let mut proj_b2 = project_payload(&format!("A-{tag}"), "B copy");
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(proj_b2.clone()),
            Some(&cookie_b),
            Some(&csrf_b),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        proj_b2["code"] = json!(format!("B-{tag}"));
    }

    #[tokio::test]
    async fn phase3_role_permissions_enforced_server_side() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, _pass) = make_org(&pool, &tag).await;
        let org_id = _org.id.clone();
        let app = auth_app(pool.clone(), 100);

        // Admin creates one project to act on.
        let (cookie_admin, csrf_admin) = login_as(
            &app,
            &pool,
            &org_id,
            &format!("{tag}-admin"),
            Role::CompanyAdmin,
            "admin pass 123",
        )
        .await;
        let (s, _h, b) = raw_request(
            &app,
            Method::POST,
            "/api/projects",
            Some(project_payload(&format!("R-{tag}"), "Perm")),
            Some(&cookie_admin),
            Some(&csrf_admin),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        let project_id = b["id"].as_str().unwrap().to_owned();

        for (role, can_edit, can_archive) in [
            (Role::CompanyAdmin, true, true),
            (Role::ProjectManager, true, true),
            (Role::Engineer, true, false),
            (Role::Estimator, true, false),
            (Role::Accountant, false, false),
            (Role::Viewer, false, false),
        ] {
            let suffix = format!("{tag}-{}", role.as_str().replace('_', "-"));
            let (cookie, csrf) =
                login_as(&app, &pool, &org_id, &suffix, role, "role pass 1234").await;

            // View is allowed for every role.
            let (s, _h, _b) = raw_request(
                &app,
                Method::GET,
                "/api/projects",
                None,
                Some(&cookie),
                None,
            )
            .await;
            assert_eq!(s, StatusCode::OK, "{role:?} list projects");
            let (s, _h, _b) = raw_request(
                &app,
                Method::GET,
                "/api/dashboard",
                None,
                Some(&cookie),
                None,
            )
            .await;
            assert_eq!(s, StatusCode::OK, "{role:?} dashboard");

            // Create client.
            let (s, _h, _b) = raw_request(
                &app,
                Method::POST,
                "/api/clients",
                Some(client_payload("X")),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            assert_eq!(
                s,
                if can_edit {
                    StatusCode::OK
                } else {
                    StatusCode::FORBIDDEN
                },
                "{role:?} create client"
            );

            // Create project.
            let (s, _h, _b) = raw_request(
                &app,
                Method::POST,
                "/api/projects",
                Some(project_payload(&format!("cr-{}", role.as_str()), "p")),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            assert_eq!(
                s,
                if can_edit {
                    StatusCode::OK
                } else {
                    StatusCode::FORBIDDEN
                },
                "{role:?} create project"
            );

            // Archive requires admin/PM.
            let (s, _h, _b) = raw_request(
                &app,
                Method::POST,
                &format!("/api/projects/{project_id}/archive"),
                Some(json!({})),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            let expected = if can_archive {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            };
            assert_eq!(s, expected, "{role:?} archive project");

            // Edit (PATCH) requires edit permission.
            let mut edit_payload = project_payload(&format!("E{tag}"), "perm-edit");
            edit_payload["version"] = json!(1);
            let (s, _h, _b) = raw_request(
                &app,
                Method::PATCH,
                &format!("/api/projects/{project_id}"),
                Some(edit_payload),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            // After archive by admin/PM the version changed; only assert the
            // permission gate, so use a fresh project version-agnostic check:
            // forbidden roles must get 403 regardless.
            if can_edit {
                assert!(
                    s == StatusCode::OK
                        || s == StatusCode::CONFLICT
                        || s == StatusCode::UNPROCESSABLE_ENTITY,
                    "{role:?} edit project unexpected {s}"
                );
            } else {
                assert_eq!(s, StatusCode::FORBIDDEN, "{role:?} edit project");
            }
        }
    }

    #[tokio::test]
    async fn dashboard_aggregates_are_correct() {
        let pool = test_pool().await;
        let tag = uniq();
        let (_org, _admin, password) = make_org(&pool, &tag).await;
        let app = auth_app(pool.clone(), 100);
        let (status, headers, body) =
            login(&app, &format!("admin-{tag}@example.com"), &password).await;
        assert_eq!(status, StatusCode::OK);
        let (token, csrf) = session_from_login(&headers, &body);
        let cookie = format!("estimator_session={token}");

        // Two active-ish projects + one completed + one archived.
        for (i, status_v) in ["ongoing", "planning", "completed"].iter().enumerate() {
            let mut p = project_payload(&format!("D{tag}{i}"), &format!("D{i}"));
            p["status"] = json!(status_v);
            p["estimated_budget"] = json!(format!("1000.{}", i));
            let (s, _h, b) = raw_request(
                &app,
                Method::POST,
                "/api/projects",
                Some(p),
                Some(&cookie),
                Some(&csrf),
            )
            .await;
            assert_eq!(s, StatusCode::OK, "body: {b}");
            if i == 2 {
                let id = b["id"].as_str().unwrap().to_owned();
                let (s, _h, _b) = raw_request(
                    &app,
                    Method::POST,
                    &format!("/api/projects/{id}/archive"),
                    Some(json!({})),
                    Some(&cookie),
                    Some(&csrf),
                )
                .await;
                assert_eq!(s, StatusCode::OK);
            }
        }

        let (s, _h, b) = raw_request(
            &app,
            Method::GET,
            "/api/dashboard",
            None,
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK, "body: {b}");
        // archived project excluded entirely
        assert_eq!(b["total_projects"], 2);
        assert_eq!(b["active_projects"], 2);
        assert_eq!(b["completed_projects"], 0);
        // budgets: 1000.0 + 1000.1 = 200010 minor (archived excluded)
        assert_eq!(b["total_budget"], 200010);
        assert_eq!(b["currency_code"], "BDT");
        assert_eq!(b["recent_projects"].as_array().unwrap().len(), 2);
    }

    /// Phase 2 -> Phase 3 upgrade: org/user data created at schema v2 must
    /// survive the 0003 migration; currency defaults to BDT.
    #[tokio::test]
    async fn migration_0002_to_0003_upgrade_preserves_data() {
        let root_password =
            std::env::var("MYSQL_ROOT_PASSWORD").unwrap_or_else(|_| "rootpassword".to_owned());
        let port = std::env::var("MYSQL_PORT").unwrap_or_else(|_| "3307".to_owned());
        let admin_url = format!("mysql://root:{root_password}@127.0.0.1:{port}/mysql");
        let scratch = "estimator_upgrade_0003";

        let admin = MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&admin_url)
            .await
            .expect("root connection for scratch db");
        sqlx::query(&format!("DROP DATABASE IF EXISTS {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        sqlx::query(&format!("CREATE DATABASE {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;

        let url = format!("mysql://root:{root_password}@127.0.0.1:{port}/{scratch}");
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();

        // Apply migrations v1 and v2 manually (the Phase-2 state).
        for version in [1i64, 2] {
            let mig = MIGRATOR
                .iter()
                .find(|m| m.version == version)
                .unwrap()
                .clone();
            for stmt in mig.sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                sqlx::query(stmt).execute(&pool).await.unwrap();
            }
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
                    version BIGINT PRIMARY KEY,
                    description TEXT NOT NULL,
                    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                    success BOOLEAN NOT NULL,
                    checksum BLOB NOT NULL,
                    execution_time BIGINT NOT NULL
                )",
            )
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
                 VALUES (?, ?, TRUE, ?, 0)",
            )
            .bind(version)
            .bind(mig.description.as_ref())
            .bind(mig.checksum.as_ref())
            .execute(&pool)
            .await
            .unwrap();
        }

        // Phase-2-shaped data.
        let org_id = estimator_core::new_id();
        let now = estimator_core::now_unix();
        sqlx::query(
            "INSERT INTO organizations (id, name, created_at, updated_at) VALUES (?, 'Old Org', ?, ?)",
        )
        .bind(&org_id)
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO users (id, organization_id, email, display_name, password_hash, role, is_active, created_at, updated_at)
             VALUES (?, ?, 'old@example.com', 'Old Admin', 'x', 'company_admin', 1, ?, ?)",
        )
        .bind(estimator_core::new_id())
        .bind(&org_id)
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();

        // Upgrade: only 0003 applies.
        MIGRATOR.run(&pool).await.unwrap();

        let v: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'schema_version'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, "3");
        // Existing org kept; currency defaulted.
        let (name, currency): (String, String) =
            sqlx::query_as("SELECT name, currency_code FROM organizations WHERE id = ?")
                .bind(&org_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(name, "Old Org");
        assert_eq!(currency, "BDT");
        let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(users, 1);
        for table in ["clients", "projects"] {
            let n: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM information_schema.tables
                 WHERE table_schema = ? AND table_name = ?",
            )
            .bind(scratch)
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }

        pool.close().await;
        let admin = MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&admin_url)
            .await
            .unwrap();
        sqlx::query(&format!("DROP DATABASE IF EXISTS {scratch}"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
