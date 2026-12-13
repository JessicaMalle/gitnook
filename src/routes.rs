use crate::config::Config;
use crate::db::{Db, RepoRecord, User};
use crate::git::{
    clone_bare_repo, get_blob, get_commit_diff, get_commits, get_raw_blob, get_tree,
    init_bare_repo, last_commit_meta, list_branches, repo_bare_path, resolve_branch,
};
use crate::security::{AuthRateLimiter, PendingTotpStore};
use crate::totp;
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Embed)]
#[folder = "web/dist"]
struct WebAssets;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub db: Db,
    pub limiter: AuthRateLimiter,
    pub pending_totp: PendingTotpStore,
}

#[derive(Serialize)]
pub struct RepoSummaryResponse {
    pub id: i64,
    pub owner: String,
    pub name: String,
    pub description: String,
    pub is_private: bool,
    pub default_branch: String,
    pub pinned: bool,
    pub created_at: String,
    pub last_commit_message: Option<String>,
    pub last_commit_date: Option<String>,
    pub branches: Vec<String>,
    pub can_write: bool,
}

fn enrich_repo(state: &AppState, repo: RepoRecord, viewer: Option<&User>) -> RepoSummaryResponse {
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let branches = list_branches(&bare);
    let branch = resolve_branch(&bare, None, &repo.default_branch);
    let (last_commit_message, last_commit_date) = if branches.is_empty() {
        (None, None)
    } else {
        last_commit_meta(&bare, &branch)
    };
    let can_write = state.db.can_write_repo(&repo, viewer);
    RepoSummaryResponse {
        id: repo.id,
        owner: repo.owner,
        name: repo.name,
        description: repo.description,
        is_private: repo.is_private,
        default_branch: repo.default_branch,
        pinned: repo.pinned,
        created_at: repo.created_at,
        last_commit_message,
        last_commit_date,
        branches,
        can_write,
    }
}

fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("gitnook_session=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn current_user(state: &AppState, headers: &HeaderMap) -> Option<User> {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            if let Ok(Some(u)) = state.db.authenticate_pat(bearer.trim()) {
                return Some(u);
            }
        }
    }
    let cookie = extract_session_cookie(headers)?;
    state.db.get_user_by_session(&cookie).ok().flatten()
}

fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

pub async fn health() -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "service": "gitnook",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

pub async fn auth_me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let count = state.db.user_count().unwrap_or(0);
    let user = current_user(&state, &headers);
    Json(json!({
        "needs_setup": count == 0,
        "user": user,
        "version": env!("CARGO_PKG_VERSION"),
        "public_url": state.config.public_url,
        "ssh_host": state.config.ssh_host,
        "ssh_port": state.config.ssh_port,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct AuthPayload {
    pub username: String,
    pub password: String,
}

fn is_https_request(headers: &HeaderMap, public_url: &str) -> bool {
    if public_url.trim().to_ascii_lowercase().starts_with("https://") {
        return true;
    }
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').next().map(str::trim).is_some_and(|p| p.eq_ignore_ascii_case("https")))
}

fn build_session_cookie(session: &str, max_age: u64, headers: &HeaderMap, public_url: &str) -> String {
    let secure = if is_https_request(headers, public_url) {
        "; Secure"
    } else {
        ""
    };
    format!("gitnook_session={session}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

fn header_user_agent(headers: &HeaderMap) -> String {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

pub async fn auth_setup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AuthPayload>,
) -> Response {
    let ip = AuthRateLimiter::client_ip(&headers);
    if let Err(secs) = state.limiter.check_allowed(&ip) {
        return err_json(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Trop de tentatives, réessaie dans {secs} s"),
        );
    }
    if state.db.user_count().unwrap_or(1) > 0 {
        state
            .limiter
            .record_failure_with_log(&ip, "web-setup", "already_initialized");
        return err_json(StatusCode::FORBIDDEN, "GitNook est déjà initialisé");
    }
    let user = match state.db.create_user(&body.username, &body.password, true) {
        Ok(u) => u,
        Err(e) => {
            state
                .limiter
                .record_failure_with_log(&ip, "web-setup", "bad_input");
            return err_json(StatusCode::BAD_REQUEST, e);
        }
    };
    let ua = header_user_agent(&headers);
    let Ok(session) = state.db.create_session_with_meta(user.id, &ip, &ua) else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "Session impossible");
    };
    state.limiter.record_success(&ip);
    state
        .db
        .record_audit(Some(user.id), "admin_setup", &ip, &user.username);
    let cookie = build_session_cookie(&session, 2_592_000, &headers, &state.config.public_url);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::SET_COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&json!({ "user": user })).unwrap(),
        ))
        .unwrap()
}

pub async fn auth_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AuthPayload>,
) -> Response {
    let ip = AuthRateLimiter::client_ip(&headers);
    if let Err(secs) = state.limiter.check_allowed(&ip) {
        return err_json(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Trop de tentatives, réessaie dans {secs} s"),
        );
    }
    let Ok(Some(user)) = state.db.authenticate_password(&body.username, &body.password) else {
        state
            .limiter
            .record_failure_with_log(&ip, "web-login", body.username.trim());
        state
            .db
            .record_audit(None, "login_fail", &ip, body.username.trim());
        return err_json(StatusCode::UNAUTHORIZED, "Identifiants invalides");
    };

    if state.db.is_totp_enabled(user.id).unwrap_or(false) {
        let challenge = state.pending_totp.create(user.id);
        return Json(json!({
            "requires_2fa": true,
            "challenge": challenge,
        }))
        .into_response();
    }

    let ua = header_user_agent(&headers);
    let Ok(session) = state.db.create_session_with_meta(user.id, &ip, &ua) else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "Session impossible");
    };
    state.limiter.record_success(&ip);
    state
        .db
        .record_audit(Some(user.id), "login_ok", &ip, &user.username);
    let cookie = build_session_cookie(&session, 2_592_000, &headers, &state.config.public_url);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::SET_COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&json!({ "user": user })).unwrap(),
        ))
        .unwrap()
}

#[derive(Deserialize)]
pub struct Verify2faPayload {
    pub challenge: String,
    pub code: String,
}

pub async fn auth_verify_2fa(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Verify2faPayload>,
) -> Response {
    let ip = AuthRateLimiter::client_ip(&headers);
    if let Err(secs) = state.limiter.check_allowed(&ip) {
        return err_json(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Trop de tentatives, réessaie dans {secs} s"),
        );
    }
    let Some(user_id) = state.pending_totp.peek_user_id(&body.challenge) else {
        return err_json(
            StatusCode::UNAUTHORIZED,
            "Session 2FA expirée — reconnecte-toi",
        );
    };

    let totp_ok = match state.db.get_totp_secret(user_id) {
        Ok(Some(secret)) => totp::verify_totp(&secret, &body.code),
        _ => false,
    };
    let used_recovery = if !totp_ok {
        state
            .db
            .consume_recovery_code(user_id, &body.code)
            .unwrap_or(false)
    } else {
        false
    };

    if !totp_ok && !used_recovery {
        state
            .limiter
            .record_failure_with_log(&ip, "web-2fa", "bad_code");
        state
            .db
            .record_audit(Some(user_id), "login_2fa_fail", &ip, "Code 2FA invalide");
        return err_json(StatusCode::UNAUTHORIZED, "Code 2FA ou de secours invalide");
    }

    let _ = state.pending_totp.consume(&body.challenge);
    let Ok(Some(user)) = state.db.get_user_by_id(user_id) else {
        return err_json(StatusCode::UNAUTHORIZED, "Utilisateur introuvable");
    };
    let ua = header_user_agent(&headers);
    let Ok(session) = state.db.create_session_with_meta(user.id, &ip, &ua) else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "Session impossible");
    };
    state.limiter.record_success(&ip);
    state.db.record_audit(
        Some(user.id),
        if used_recovery {
            "login_recovery_ok"
        } else {
            "login_2fa_ok"
        },
        &ip,
        &user.username,
    );

    let cookie = build_session_cookie(&session, 2_592_000, &headers, &state.config.public_url);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::SET_COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&json!({ "user": user })).unwrap(),
        ))
        .unwrap()
}

pub async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(tok) = extract_session_cookie(&headers) {
        let _ = state.db.delete_session(&tok);
    }
    let cookie = build_session_cookie("", 0, &headers, &state.config.public_url);
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::SET_COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json");
    if is_https_request(&headers, &state.config.public_url) {
        builder = builder.header("Clear-Site-Data", "\"cookies\"");
    }
    builder.body(axum::body::Body::from("{}")).unwrap()
}

pub async fn list_repos(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(repos) = state.db.list_repos_for_user(viewer.as_ref()) else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "Erreur lecture dépôts");
    };
    let enriched: Vec<_> = repos
        .into_iter()
        .map(|r| enrich_repo(&state, r, viewer.as_ref()))
        .collect();
    Json(enriched).into_response()
}

#[derive(Deserialize)]
pub struct CreateRepoPayload {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_private")]
    pub is_private: bool,
    pub import_url: Option<String>,
}
fn default_private() -> bool {
    true
}

pub async fn create_repo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRepoPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let repo = match state
        .db
        .create_repo(user.id, &body.name, &body.description, body.is_private)
    {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let git_res = if let Some(url) = body.import_url.as_deref().filter(|u| !u.trim().is_empty()) {
        clone_bare_repo(url.trim(), &bare)
    } else {
        init_bare_repo(&bare)
    };
    if let Err(e) = git_res {
        let _ = state.db.delete_repo(repo.id);
        let _ = std::fs::remove_dir_all(&bare);
        return err_json(StatusCode::BAD_REQUEST, e);
    }
    Json(enrich_repo(&state, repo, Some(&user))).into_response()
}

pub async fn get_repo(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    Json(enrich_repo(&state, repo, viewer.as_ref())).into_response()
}

#[derive(Deserialize)]
pub struct UpdateRepoPayload {
    pub description: Option<String>,
    pub is_private: Option<bool>,
    pub pinned: Option<bool>,
}

pub async fn update_repo(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<UpdateRepoPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_write_repo(&repo, Some(&user)) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    match state.db.update_repo(
        repo.id,
        body.description.as_deref(),
        body.is_private,
        body.pinned,
    ) {
        Ok(updated) => Json(enrich_repo(&state, updated, Some(&user))).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn delete_repo(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_write_repo(&repo, Some(&user)) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let _ = state.db.delete_repo(repo.id);
    let _ = std::fs::remove_dir_all(&bare);
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct TreeQuery {
    pub branch: Option<String>,
    pub path: Option<String>,
}

pub async fn repo_tree(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    Query(q): Query<TreeQuery>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let branch = resolve_branch(&bare, q.branch.as_deref(), &repo.default_branch);
    match get_tree(&bare, &branch, q.path.as_deref().unwrap_or("")) {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub struct BlobQuery {
    pub branch: String,
    pub path: String,
}

pub async fn repo_blob(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    Query(q): Query<BlobQuery>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    match get_blob(&bare, &q.branch, &q.path) {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn repo_raw(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    Query(q): Query<BlobQuery>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let branch = resolve_branch(&bare, Some(&q.branch), &repo.default_branch);
    let bytes = match get_raw_blob(&bare, &branch, &q.path) {
        Ok(b) => b,
        Err(e) => return err_json(StatusCode::NOT_FOUND, e),
    };

    let guessed = mime_guess::from_path(&q.path).first_or_octet_stream();
    let mime_str = guessed.essence_str();
    let content_type = if mime_str == "text/html" || mime_str == "application/xhtml+xml" {
        "text/plain; charset=utf-8"
    } else {
        guessed.as_ref()
    };

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "private, max-age=60");

    if mime_str == "image/svg+xml" {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }

    builder.body(axum::body::Body::from(bytes)).unwrap()
}

#[derive(Deserialize)]
pub struct CommitsQuery {
    pub branch: Option<String>,
}

pub async fn repo_commits(
    State(state): State<AppState>,
    AxumPath((owner, name)): AxumPath<(String, String)>,
    Query(q): Query<CommitsQuery>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    let branch = resolve_branch(&bare, q.branch.as_deref(), &repo.default_branch);
    match get_commits(&bare, &branch, 60) {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn repo_commit_diff(
    State(state): State<AppState>,
    AxumPath((owner, name, hash)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    let viewer = current_user(&state, &headers);
    let Ok(Some(repo)) = state.db.get_repo(&owner, &name) else {
        return err_json(StatusCode::NOT_FOUND, "Dépôt introuvable");
    };
    if !state.db.can_read_repo(&repo, viewer.as_ref()) {
        return err_json(StatusCode::FORBIDDEN, "Accès refusé");
    }
    let bare = repo_bare_path(&state.config.repos_dir(), &repo.owner, &repo.name);
    match get_commit_diff(&bare, &hash) {
        Ok(diff) => Json(json!({ "diff": diff })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn list_tokens(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    match state.db.list_access_tokens(user.id) {
        Ok(list) => Json(list).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub struct CreateTokenPayload {
    pub name: String,
    pub expires_days: Option<i64>,
}

pub async fn create_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateTokenPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let ip = AuthRateLimiter::client_ip(&headers);
    match state
        .db
        .create_access_token(user.id, &body.name, body.expires_days)
    {
        Ok((token, info)) => {
            state
                .db
                .record_audit(Some(user.id), "token_created", &ip, &info.name);
            Json(json!({ "token": token, "info": info })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn delete_token(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let ip = AuthRateLimiter::client_ip(&headers);
    let _ = state.db.delete_access_token(user.id, id);
    state
        .db
        .record_audit(Some(user.id), "token_deleted", &ip, &format!("id={id}"));
    Json(json!({ "ok": true })).into_response()
}

pub async fn list_ssh_keys(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    match state.db.list_ssh_keys(user.id) {
        Ok(list) => Json(list).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub struct AddSshKeyPayload {
    pub title: String,
    pub public_key: String,
}

pub async fn add_ssh_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AddSshKeyPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let ip = AuthRateLimiter::client_ip(&headers);
    match state.db.add_ssh_key(user.id, &body.title, &body.public_key) {
        Ok(info) => {
            state
                .db
                .record_audit(Some(user.id), "ssh_key_added", &ip, &info.title);
            Json(info).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn delete_ssh_key(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let ip = AuthRateLimiter::client_ip(&headers);
    let _ = state.db.delete_ssh_key(user.id, id);
    state
        .db
        .record_audit(Some(user.id), "ssh_key_deleted", &ip, &format!("id={id}"));
    Json(json!({ "ok": true })).into_response()
}

pub async fn security_status(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let totp_enabled = state.db.is_totp_enabled(user.id).unwrap_or(false);
    let recovery_codes_remaining = state.db.count_recovery_codes(user.id).unwrap_or(0);
    let cookie = extract_session_cookie(&headers);
    let sessions = state
        .db
        .list_sessions(user.id, cookie.as_deref())
        .unwrap_or_default();
    let audit_logs = state
        .db
        .list_audit_logs(user.id, user.is_admin, 50)
        .unwrap_or_default();
    Json(json!({
        "totp_enabled": totp_enabled,
        "recovery_codes_remaining": recovery_codes_remaining,
        "sessions": sessions,
        "audit_logs": audit_logs,
    }))
    .into_response()
}

pub async fn security_2fa_setup(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let secret = totp::generate_base32_secret();
    if let Err(e) = state.db.set_totp_pending_secret(user.id, &secret) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let uri = totp::build_otpauth_uri("GitNook", &user.username, &secret);
    let qr_data_uri = match totp::qr_svg_data_uri(&uri) {
        Ok(u) => u,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    Json(json!({
        "secret": secret,
        "otpauth_uri": uri,
        "qr_data_uri": qr_data_uri,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct Enable2faPayload {
    pub code: String,
}

pub async fn security_2fa_enable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Enable2faPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let Ok(Some(pending_secret)) = state.db.get_totp_pending_secret(user.id) else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "Aucune configuration 2FA en cours — relance l'assistant",
        );
    };
    if !totp::verify_totp(&pending_secret, &body.code) {
        return err_json(
            StatusCode::BAD_REQUEST,
            "Code à 6 chiffres invalide (vérifie l'heure de ton appareil)",
        );
    }
    let recovery_codes = totp::generate_recovery_codes(8);
    if let Err(e) = state
        .db
        .enable_totp_with_recovery_codes(user.id, &pending_secret, &recovery_codes)
    {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let ip = AuthRateLimiter::client_ip(&headers);
    state
        .db
        .record_audit(Some(user.id), "2fa_enabled", &ip, &user.username);
    Json(json!({ "recovery_codes": recovery_codes })).into_response()
}

#[derive(Deserialize)]
pub struct Disable2faPayload {
    pub password: String,
    pub code: String,
}

pub async fn security_2fa_disable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Disable2faPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    if !state
        .db
        .verify_user_password(user.id, &body.password)
        .unwrap_or(false)
    {
        return err_json(StatusCode::UNAUTHORIZED, "Mot de passe incorrect");
    }
    let totp_ok = match state.db.get_totp_secret(user.id) {
        Ok(Some(secret)) => totp::verify_totp(&secret, &body.code),
        _ => false,
    };
    let rec_ok = if !totp_ok {
        state
            .db
            .consume_recovery_code(user.id, &body.code)
            .unwrap_or(false)
    } else {
        false
    };
    if !totp_ok && !rec_ok {
        return err_json(StatusCode::UNAUTHORIZED, "Code 2FA ou de secours invalide");
    }
    if let Err(e) = state.db.disable_totp(user.id) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let ip = AuthRateLimiter::client_ip(&headers);
    state
        .db
        .record_audit(Some(user.id), "2fa_disabled", &ip, &user.username);
    Json(json!({ "ok": true })).into_response()
}

pub async fn security_revoke_session(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    if let Err(e) = state.db.revoke_session_by_prefix(user.id, &session_id) {
        return err_json(StatusCode::BAD_REQUEST, e);
    }
    let ip = AuthRateLimiter::client_ip(&headers);
    state
        .db
        .record_audit(Some(user.id), "session_revoked", &ip, &session_id);
    Json(json!({ "ok": true })).into_response()
}

pub async fn security_revoke_other_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    let cookie = extract_session_cookie(&headers);
    let count = state
        .db
        .revoke_other_sessions(user.id, cookie.as_deref())
        .unwrap_or(0);
    let ip = AuthRateLimiter::client_ip(&headers);
    state.db.record_audit(
        Some(user.id),
        "sessions_revoked_other",
        &ip,
        &format!("count={count}"),
    );
    Json(json!({ "revoked": count })).into_response()
}

pub async fn admin_list_users(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    if !user.is_admin {
        return err_json(StatusCode::FORBIDDEN, "Réservé à l'administrateur");
    }
    match state.db.list_users() {
        Ok(list) => Json(list).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub struct CreateUserPayload {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub is_admin: bool,
}

pub async fn admin_create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateUserPayload>,
) -> Response {
    let Some(user) = current_user(&state, &headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "Connexion requise");
    };
    if !user.is_admin {
        return err_json(StatusCode::FORBIDDEN, "Réservé à l'administrateur");
    }
    match state
        .db
        .create_user(&body.username, &body.password, body.is_admin)
    {
        Ok(created) => Json(created).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn static_handler(uri: axum::http::Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    let path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(file) = WebAssets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime.as_ref())
            .body(axum::body::Body::from(file.data.into_owned()))
            .unwrap();
    }

    if let Some(index) = WebAssets::get("index.html") {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(axum::body::Body::from(index.data.into_owned()))
            .unwrap();
    }

    StatusCode::NOT_FOUND.into_response()
}
