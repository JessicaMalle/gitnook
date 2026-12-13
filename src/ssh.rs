use crate::db::{Db, User};
use crate::git::repo_bare_path;
use crate::security::AuthRateLimiter;
use async_trait::async_trait;
use russh::server::{Auth, Msg, Server as _, Session};
use russh::{Channel, ChannelId, CryptoVec};
use russh_keys::key::{KeyPair, PublicKey};
use russh_keys::PublicKeyBase64;
use sha2::{Digest, Sha256};
use base64::Engine;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStdin, Command};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct SshServer {
    pub db: Db,
    pub repos_dir: PathBuf,
    pub limiter: AuthRateLimiter,
}

impl russh::server::Server for SshServer {
    type Handler = SshClientHandler;

    fn new_client(&mut self, peer_addr: Option<std::net::SocketAddr>) -> Self::Handler {
        let peer_ip = peer_addr
            .map(|a| a.ip().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        SshClientHandler {
            db: self.db.clone(),
            repos_dir: self.repos_dir.clone(),
            limiter: self.limiter.clone(),
            peer_ip,
            user: None,
            stdin_pipes: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

pub struct SshClientHandler {
    db: Db,
    repos_dir: PathBuf,
    limiter: AuthRateLimiter,
    peer_ip: String,
    user: Option<User>,
    stdin_pipes: Arc<Mutex<HashMap<ChannelId, ChildStdin>>>,
}

fn parse_git_exec(cmd: &str) -> Option<(&'static str, String, String)> {
    let trimmed = cmd.trim();
    let (service, rest) = if let Some(r) = trimmed.strip_prefix("git-upload-pack ") {
        ("git-upload-pack", r)
    } else if let Some(r) = trimmed.strip_prefix("git upload-pack ") {
        ("git-upload-pack", r)
    } else if let Some(r) = trimmed.strip_prefix("git-receive-pack ") {
        ("git-receive-pack", r)
    } else if let Some(r) = trimmed.strip_prefix("git receive-pack ") {
        ("git-receive-pack", r)
    } else {
        return None;
    };

    let clean_path = rest.trim().trim_matches('\'').trim_matches('"').trim_start_matches('/');
    let mut parts = clean_path.split('/');
    let owner = parts.next()?.trim().to_string();
    let repo = parts.next()?.trim().trim_end_matches(".git").to_string();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((service, owner, repo))
}

#[async_trait]
impl russh::server::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        _user: &str,
        public_key: &PublicKey,
    ) -> Result<Auth, Self::Error> {
        if self.limiter.check_allowed(&self.peer_ip).is_err() {
            return Ok(Auth::Reject {
                proceed_with_methods: None,
            });
        }
        let raw_bytes = public_key.public_key_bytes();
        let digest = Sha256::digest(&raw_bytes);
        let fp = format!(
            "SHA256:{}",
            base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest)
        );
        if let Ok(Some(u)) = self.db.find_user_by_ssh_fingerprint(&fp) {
            self.limiter.record_success(&self.peer_ip);
            self.db
                .record_audit(Some(u.id), "ssh_auth_ok", &self.peer_ip, &u.username);
            self.user = Some(u);
            Ok(Auth::Accept)
        } else {
            self.limiter
                .record_failure_with_log(&self.peer_ip, "ssh", "unknown_key");
            self.db
                .record_audit(None, "ssh_auth_fail", &self.peer_ip, "Clé SSH inconnue");
            Ok(Auth::Reject {
                proceed_with_methods: None,
            })
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        _session: &mut Session,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd_str = String::from_utf8_lossy(data).to_string();
        let Some((service, owner, repo_name)) = parse_git_exec(&cmd_str) else {
            let _ = session.extended_data(
                channel,
                1,
                CryptoVec::from_slice(b"GitNook: commande SSH non autorisee.\r\n"),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.eof(channel);
            let _ = session.close(channel);
            return Ok(());
        };

        let Ok(Some(repo)) = self.db.get_repo(&owner, &repo_name) else {
            let _ = session.extended_data(
                channel,
                1,
                CryptoVec::from_slice(b"GitNook: depot introuvable.\r\n"),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.eof(channel);
            let _ = session.close(channel);
            return Ok(());
        };

        let write_needed = service == "git-receive-pack";
        let allowed = if write_needed {
            self.db.can_write_repo(&repo, self.user.as_ref())
        } else {
            self.db.can_read_repo(&repo, self.user.as_ref())
        };

        if !allowed {
            let _ = session.extended_data(
                channel,
                1,
                CryptoVec::from_slice(b"GitNook: acces refuse.\r\n"),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.eof(channel);
            let _ = session.close(channel);
            return Ok(());
        }

        self.db.record_audit(
            self.user.as_ref().map(|u| u.id),
            if write_needed {
                "ssh_git_write"
            } else {
                "ssh_git_read"
            },
            &self.peer_ip,
            &format!("{}/{}", repo.owner, repo.name),
        );

        let bare = repo_bare_path(&self.repos_dir, &repo.owner, &repo.name);
        let Ok(mut child) = Command::new(service)
            .arg(&bare)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        else {
            let _ = session.exit_status_request(channel, 1);
            let _ = session.close(channel);
            return Ok(());
        };

        if let Some(stdin) = child.stdin.take() {
            self.stdin_pipes.lock().await.insert(channel, stdin);
        }

        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let handle = session.handle();
        let pipes = self.stdin_pipes.clone();

        tokio::spawn(async move {
            let stdout_task = tokio::spawn({
                let handle = handle.clone();
                async move {
                    if let Some(ref mut out) = stdout {
                        let mut buf = [0u8; 16_384];
                        while let Ok(n) = out.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            let _ = handle.data(channel, CryptoVec::from_slice(&buf[..n])).await;
                        }
                    }
                }
            });
            let stderr_task = tokio::spawn({
                let handle = handle.clone();
                async move {
                    if let Some(ref mut err) = stderr {
                        let mut buf = [0u8; 4_096];
                        while let Ok(n) = err.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            let _ = handle
                                .extended_data(channel, 1, CryptoVec::from_slice(&buf[..n]))
                                .await;
                        }
                    }
                }
            });

            let _ = stdout_task.await;
            let _ = stderr_task.await;
            let code = child
                .wait()
                .await
                .map(|s| s.code().unwrap_or(1) as u32)
                .unwrap_or(1);
            pipes.lock().await.remove(&channel);
            let _ = handle.exit_status_request(channel, code).await;
            let _ = handle.eof(channel).await;
            let _ = handle.close(channel).await;
        });

        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(stdin) = self.stdin_pipes.lock().await.get_mut(&channel) {
            let _ = stdin.write_all(data).await;
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(mut stdin) = self.stdin_pipes.lock().await.remove(&channel) {
            let _ = stdin.shutdown().await;
        }
        Ok(())
    }
}

pub fn load_or_generate_host_key(path: &Path) -> Result<KeyPair, String> {
    let enforce_0600 = |p: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(not(unix))]
        let _ = p;
    };

    if path.exists() {
        enforce_0600(path);
        return russh_keys::load_secret_key(path, None)
            .map_err(|e| format!("Lecture clé hôte SSH impossible: {e}"));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let key = KeyPair::generate_ed25519();
    let mut file = std::fs::File::create(path).map_err(|e| format!("Création clé SSH: {e}"))?;
    russh_keys::encode_pkcs8_pem(&key, &mut file)
        .map_err(|e| format!("Sauvegarde clé hôte SSH impossible: {e}"))?;
    enforce_0600(path);
    Ok(key)
}

pub async fn run_ssh_server(
    addr: String,
    host_key_path: PathBuf,
    db: Db,
    repos_dir: PathBuf,
    limiter: AuthRateLimiter,
) -> Result<(), String> {
    let key = load_or_generate_host_key(&host_key_path)?;
    let config = Arc::new(russh::server::Config {
        auth_rejection_time: std::time::Duration::from_millis(200),
        keys: vec![key],
        ..Default::default()
    });
    let mut server = SshServer {
        db,
        repos_dir,
        limiter,
    };
    server
        .run_on_address(config, addr.as_str())
        .await
        .map_err(|e| format!("Serveur SSH en erreur: {e}"))
}
