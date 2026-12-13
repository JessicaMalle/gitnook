mod config;
mod db;
mod git;
mod git_http;
mod routes;
mod security;
mod ssh;
mod totp;

use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, post},
    Router,
};
use config::Config;
use db::Db;
use git_http::GitHttpState;
use routes::AppState;
use security::{AuthRateLimiter, PendingTotpStore};

#[tokio::main]
async fn main() {
    let cfg = Config::from_env();
    std::fs::create_dir_all(cfg.repos_dir()).expect("Création dossier repos impossible");
    let db = Db::open(&cfg.db_path()).expect("Initialisation SQLite impossible");

    if db.user_count().unwrap_or(0) == 0 {
        if let (Some(u), Some(p)) = (&cfg.admin_user, &cfg.admin_pass) {
            match db.create_user(u, p, true) {
                Ok(user) => println!("Admin initial créé depuis ENV : {}", user.username),
                Err(e) => eprintln!("Avertissement création admin ENV: {e}"),
            }
        }
    }

    let limiter = AuthRateLimiter::new();
    let ssh_addr = cfg.ssh_addr.clone();
    let ssh_key_path = cfg.ssh_host_key_path();
    let ssh_db = db.clone();
    let ssh_repos_dir = cfg.repos_dir();
    let ssh_limiter = limiter.clone();
    tokio::spawn(async move {
        if let Err(e) = ssh::run_ssh_server(ssh_addr, ssh_key_path, ssh_db, ssh_repos_dir, ssh_limiter).await {
            eprintln!("Erreur serveur SSH: {e}");
        }
    });

    let app_state = AppState {
        config: cfg.clone(),
        db: db.clone(),
        limiter: limiter.clone(),
        pending_totp: PendingTotpStore::new(),
    };
    let git_state = GitHttpState {
        db,
        repos_dir: cfg.repos_dir(),
        limiter,
    };

    let api_router = Router::new()
        .route("/api/health", get(routes::health))
        .route("/api/auth/me", get(routes::auth_me))
        .route("/api/auth/setup", post(routes::auth_setup))
        .route("/api/auth/login", post(routes::auth_login))
        .route("/api/auth/verify-2fa", post(routes::auth_verify_2fa))
        .route("/api/auth/logout", post(routes::auth_logout))
        .route("/api/security/status", get(routes::security_status))
        .route("/api/security/2fa/setup", post(routes::security_2fa_setup))
        .route("/api/security/2fa/enable", post(routes::security_2fa_enable))
        .route("/api/security/2fa/disable", post(routes::security_2fa_disable))
        .route(
            "/api/security/sessions/{session_id}",
            delete(routes::security_revoke_session),
        )
        .route(
            "/api/security/sessions/revoke-all",
            post(routes::security_revoke_other_sessions),
        )
        .route("/api/repos", get(routes::list_repos).post(routes::create_repo))
        .route(
            "/api/repos/{owner}/{name}",
            get(routes::get_repo)
                .patch(routes::update_repo)
                .delete(routes::delete_repo),
        )
        .route("/api/repos/{owner}/{name}/tree", get(routes::repo_tree))
        .route("/api/repos/{owner}/{name}/blob", get(routes::repo_blob))
        .route("/api/repos/{owner}/{name}/raw", get(routes::repo_raw))
        .route("/api/repos/{owner}/{name}/commits", get(routes::repo_commits))
        .route(
            "/api/repos/{owner}/{name}/commits/{hash}",
            get(routes::repo_commit_diff),
        )
        .route("/api/tokens", get(routes::list_tokens).post(routes::create_token))
        .route("/api/tokens/{id}", delete(routes::delete_token))
        .route(
            "/api/ssh-keys",
            get(routes::list_ssh_keys).post(routes::add_ssh_key),
        )
        .route("/api/ssh-keys/{id}", delete(routes::delete_ssh_key))
        .route(
            "/api/admin/users",
            get(routes::admin_list_users).post(routes::admin_create_user),
        )
        .layer(middleware::from_fn(security::csrf_api_middleware))
        .with_state(app_state);

    let git_router = Router::new()
        .route("/{owner}/{repo_git}/info/refs", get(git_http::info_refs))
        .route("/{owner}/{repo_git}/git-upload-pack", post(git_http::upload_pack))
        .route("/{owner}/{repo_git}/git-receive-pack", post(git_http::receive_pack))
        .layer(DefaultBodyLimit::disable())
        .with_state(git_state);

    let app = api_router
        .merge(git_router)
        .fallback(routes::static_handler)
        .layer(middleware::from_fn(security::security_headers_middleware));

    println!("GitNook prêt !");
    println!("  HTTP / Web UI : http://{}", cfg.http_addr);
    println!("  SSH Git       : {}", cfg.ssh_addr);
    println!("  Données       : {}", cfg.data_dir.display());

    let listener = tokio::net::TcpListener::bind(&cfg.http_addr)
        .await
        .expect("Impossible d'ouvrir le port HTTP");
    axum::serve(listener, app).await.expect("Erreur serveur HTTP");
}
