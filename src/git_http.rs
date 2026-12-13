use crate::db::{Db, RepoRecord, User};
use crate::git::repo_bare_path;
use crate::security::AuthRateLimiter;
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use base64::Engine;
use futures_util::StreamExt;
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Clone)]
pub struct GitHttpState {
    pub db: Db,
    pub repos_dir: PathBuf,
    pub limiter: AuthRateLimiter,
}

#[derive(Deserialize)]
pub struct InfoRefsQuery {
    pub service: String,
}

fn extract_basic_auth(headers: &HeaderMap) -> Option<(String, String)> {
    let val = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let encoded = val.strip_prefix("Basic ")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    let decoded = String::from_utf8(bytes).ok()?;
    let (user, pass) = decoded.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

fn authenticate_http(db: &Db, headers: &HeaderMap) -> Option<User> {
    let (_username, secret) = extract_basic_auth(headers)?;
    // Account passwords are never accepted on Git HTTP — only HTTP Access Tokens (gnp_...)
    if let Ok(Some(u)) = db.authenticate_pat(&secret) {
        return Some(u);
    }
    None
}

fn unauthorized_response() -> Response {
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .header(header::WWW_AUTHENTICATE, "Basic realm=\"GitNook\"")
        .body(Body::from(
            "Authentification requise (utilisez un Token d'accès HTTP gnp_... ou SSH)",
        ))
        .unwrap()
}

pub fn pkt_line(data: &str) -> Vec<u8> {
    let len = data.len() + 4;
    let mut out = format!("{len:04x}").into_bytes();
    out.extend_from_slice(data.as_bytes());
    out
}

fn authorize_git_access(
    state: &GitHttpState,
    headers: &HeaderMap,
    owner: &str,
    repo_raw: &str,
    write_needed: bool,
) -> Result<(RepoRecord, PathBuf), Response> {
    let repo_name = repo_raw.trim_end_matches(".git");
    let has_auth = headers.contains_key(header::AUTHORIZATION);
    let ip = AuthRateLimiter::client_ip(headers);
    if has_auth && state.limiter.check_allowed(&ip).is_err() {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Trop de tentatives, réessaie dans une minute",
        )
            .into_response());
    }

    let user = authenticate_http(&state.db, headers);
    if has_auth {
        if user.is_none() {
            state
                .limiter
                .record_failure_with_log(&ip, "git-http", &format!("{owner}/{repo_name}"));
            state.db.record_audit(
                None,
                "git_http_auth_fail",
                &ip,
                &format!("{owner}/{repo_name}"),
            );
        } else {
            state.limiter.record_success(&ip);
        }
    }

    let repo = state
        .db
        .get_repo(owner, repo_name)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?
        .ok_or_else(|| StatusCode::NOT_FOUND.into_response())?;

    let allowed = if write_needed {
        state.db.can_write_repo(&repo, user.as_ref())
    } else {
        state.db.can_read_repo(&repo, user.as_ref())
    };
    if !allowed {
        return Err(if user.is_none() {
            unauthorized_response()
        } else {
            StatusCode::FORBIDDEN.into_response()
        });
    }
    if write_needed {
        state.db.record_audit(
            user.as_ref().map(|u| u.id),
            "git_http_push",
            &ip,
            &format!("{}/{}", repo.owner, repo.name),
        );
    } else if user.is_some() {
        state.db.record_audit(
            user.as_ref().map(|u| u.id),
            "git_http_pull",
            &ip,
            &format!("{}/{}", repo.owner, repo.name),
        );
    }
    let bare = repo_bare_path(&state.repos_dir, &repo.owner, &repo.name);
    if !bare.exists() {
        return Err(StatusCode::NOT_FOUND.into_response());
    }
    Ok((repo, bare))
}

pub async fn info_refs(
    State(state): State<GitHttpState>,
    AxumPath((owner, repo_raw)): AxumPath<(String, String)>,
    Query(query): Query<InfoRefsQuery>,
    headers: HeaderMap,
) -> Response {
    let write_needed = match query.service.as_str() {
        "git-upload-pack" => false,
        "git-receive-pack" => true,
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };

    let (_repo, bare) = match authorize_git_access(&state, &headers, &owner, &repo_raw, write_needed)
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let subcmd = query.service.strip_prefix("git-").unwrap_or("upload-pack");
    let output = Command::new("git")
        .arg(subcmd)
        .arg("--stateless-rpc")
        .arg("--advertise-refs")
        .arg(&bare)
        .output()
        .await;

    let Ok(out) = output else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !out.status.success() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let mut body = pkt_line(&format!("# service={}\n", query.service));
    body.extend_from_slice(b"0000");
    body.extend_from_slice(&out.stdout);

    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            format!("application/x-{}-advertisement", query.service),
        )
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from(body))
        .unwrap()
}

pub async fn upload_pack(
    State(state): State<GitHttpState>,
    AxumPath((owner, repo_raw)): AxumPath<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    run_stateless_rpc(&state, &headers, &owner, &repo_raw, "upload-pack", false, body).await
}

pub async fn receive_pack(
    State(state): State<GitHttpState>,
    AxumPath((owner, repo_raw)): AxumPath<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    run_stateless_rpc(&state, &headers, &owner, &repo_raw, "receive-pack", true, body).await
}

async fn run_stateless_rpc(
    state: &GitHttpState,
    headers: &HeaderMap,
    owner: &str,
    repo_raw: &str,
    subcmd: &str,
    write_needed: bool,
    req_body: Body,
) -> Response {
    let (_repo, bare) = match authorize_git_access(state, headers, owner, repo_raw, write_needed) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let Ok(mut child) = Command::new("git")
        .arg(subcmd)
        .arg("--stateless-rpc")
        .arg(&bare)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    if let Some(mut stdin) = child.stdin.take() {
        let mut stream = req_body.into_data_stream();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    if stdin.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = stdin.shutdown().await;
    }

    let Ok(out) = child.wait_with_output().await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !out.status.success() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
            .into_response();
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            format!("application/x-git-{}-result", subcmd),
        )
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from(out.stdout))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkt_line_formats_length_prefix() {
        assert_eq!(pkt_line("# service=git-upload-pack\n"), b"001e# service=git-upload-pack\n");
    }
}
