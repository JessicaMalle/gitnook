use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::Engine;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoRecord {
    pub id: i64,
    pub owner_id: i64,
    pub owner: String,
    pub name: String,
    pub description: String,
    pub is_private: bool,
    pub default_branch: String,
    pub pinned: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessTokenInfo {
    pub id: i64,
    pub name: String,
    pub token_prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub ip: String,
    pub user_agent: String,
    pub created_at: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub username: Option<String>,
    pub event: String,
    pub ip: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshKeyInfo {
    pub id: i64,
    pub title: String,
    pub fingerprint: String,
    pub created_at: String,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Création dossier DB: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("Ouverture SQLite: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(|e| format!("PRAGMA SQLite: {e}"))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                username TEXT NOT NULL UNIQUE COLLATE NOCASE,
                password_hash TEXT NOT NULL,
                is_admin INTEGER NOT NULL DEFAULT 0,
                totp_secret TEXT,
                totp_pending_secret TEXT,
                totp_enabled INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE IF NOT EXISTS sessions (
                token_hash TEXT PRIMARY KEY,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                ip TEXT NOT NULL DEFAULT '',
                user_agent TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE IF NOT EXISTS access_tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                token_prefix TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                last_used_at TEXT,
                expires_at TEXT
            );
            CREATE TABLE IF NOT EXISTS ssh_keys (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                title TEXT NOT NULL,
                public_key TEXT NOT NULL,
                fingerprint TEXT NOT NULL UNIQUE,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE IF NOT EXISTS repositories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                name TEXT NOT NULL COLLATE NOCASE,
                description TEXT NOT NULL DEFAULT '',
                is_private INTEGER NOT NULL DEFAULT 1,
                default_branch TEXT NOT NULL DEFAULT 'main',
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(owner_id, name)
            );
            CREATE TABLE IF NOT EXISTS collaborators (
                repo_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                role TEXT NOT NULL DEFAULT 'write',
                PRIMARY KEY (repo_id, user_id)
            );
            CREATE TABLE IF NOT EXISTS recovery_codes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                code_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS audit_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                event TEXT NOT NULL,
                ip TEXT NOT NULL DEFAULT '',
                detail TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            ",
        )
        .map_err(|e| format!("Migration SQLite: {e}"))?;

        add_column_if_missing(&conn, "users", "totp_secret TEXT")?;
        add_column_if_missing(&conn, "users", "totp_pending_secret TEXT")?;
        add_column_if_missing(&conn, "users", "totp_enabled INTEGER NOT NULL DEFAULT 0")?;
        add_column_if_missing(&conn, "sessions", "ip TEXT NOT NULL DEFAULT ''")?;
        add_column_if_missing(&conn, "sessions", "user_agent TEXT NOT NULL DEFAULT ''")?;
        add_column_if_missing(&conn, "access_tokens", "expires_at TEXT")?;
        Ok(())
    }

    pub fn user_count(&self) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn create_user(&self, username: &str, password: &str, is_admin: bool) -> Result<User, String> {
        let clean = username.trim();
        if clean.len() < 2 || clean.len() > 32 || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err("Nom d'utilisateur invalide (2-32 caractères alphanumériques, '-' ou '_')".to_string());
        }
        if password.len() < 8 {
            return Err("Le mot de passe doit faire au moins 8 caractères".to_string());
        }
        let hash = hash_password(password)?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO users (username, password_hash, is_admin) VALUES (?1, ?2, ?3)",
            params![clean, hash, if is_admin { 1 } else { 0 }],
        )
        .map_err(|e| format!("Création utilisateur impossible: {e}"))?;
        let id = conn.last_insert_rowid();
        conn.query_row(
            "SELECT id, username, is_admin, created_at FROM users WHERE id = ?1",
            params![id],
            |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    is_admin: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .map_err(|e| e.to_string())
    }

    pub fn list_users(&self) -> Result<Vec<User>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, username, is_admin, created_at FROM users ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    is_admin: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn authenticate_password(&self, username: &str, password: &str) -> Result<Option<User>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let row: Option<(i64, String, String, i64, String)> = conn
            .query_row(
                "SELECT id, username, password_hash, is_admin, created_at FROM users WHERE username = ?1",
                params![username.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let Some((id, uname, hash, is_admin, created_at)) = row else {
            return Ok(None);
        };
        if verify_password(password, &hash) {
            Ok(Some(User {
                id,
                username: uname,
                is_admin: is_admin != 0,
                created_at,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn create_session_with_meta(
        &self,
        user_id: i64,
        ip: &str,
        user_agent: &str,
    ) -> Result<String, String> {
        let raw = random_token("gns");
        let hash = sha256_hex(&raw);
        let ua_clean: String = user_agent.trim().chars().take(160).collect();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "DELETE FROM sessions WHERE created_at <= datetime('now', '-30 days')",
            [],
        );
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, ip, user_agent) VALUES (?1, ?2, ?3, ?4)",
            params![hash, user_id, ip.trim(), ua_clean],
        )
        .map_err(|e| e.to_string())?;
        Ok(raw)
    }

    pub fn list_sessions(
        &self,
        user_id: i64,
        current_raw_token: Option<&str>,
    ) -> Result<Vec<SessionInfo>, String> {
        let current_hash = current_raw_token.map(sha256_hex);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT token_hash, ip, user_agent, created_at
                 FROM sessions
                 WHERE user_id = ?1 AND created_at > datetime('now', '-30 days')
                 ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                let th: String = r.get(0)?;
                let prefix: String = th.chars().take(16).collect();
                let is_current = current_hash.as_ref().is_some_and(|ch| ch == &th);
                Ok(SessionInfo {
                    session_id: prefix,
                    ip: r.get(1)?,
                    user_agent: r.get(2)?,
                    created_at: r.get(3)?,
                    is_current,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn revoke_session_by_prefix(&self, user_id: i64, session_id_prefix: &str) -> Result<(), String> {
        let clean = session_id_prefix.trim();
        if clean.len() != 16 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Identifiant de session invalide".to_string());
        }
        let pattern = format!("{clean}%");
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND token_hash LIKE ?2",
            params![user_id, pattern],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn revoke_other_sessions(
        &self,
        user_id: i64,
        keep_raw_token: Option<&str>,
    ) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let deleted = if let Some(raw) = keep_raw_token {
            let keep_hash = sha256_hex(raw);
            conn.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2",
                params![user_id, keep_hash],
            )
            .map_err(|e| e.to_string())?
        } else {
            conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])
                .map_err(|e| e.to_string())?
        };
        Ok(deleted)
    }

    pub fn get_user_by_session(&self, raw_token: &str) -> Result<Option<User>, String> {
        let hash = sha256_hex(raw_token);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT u.id, u.username, u.is_admin, u.created_at
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ?1 AND s.created_at > datetime('now', '-30 days')",
            params![hash],
            |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    is_admin: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn delete_session(&self, raw_token: &str) -> Result<(), String> {
        let hash = sha256_hex(raw_token);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![hash])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn create_access_token(
        &self,
        user_id: i64,
        name: &str,
        expires_days: Option<i64>,
    ) -> Result<(String, AccessTokenInfo), String> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err("Le nom du token est requis".to_string());
        }
        let raw = random_token("gnp");
        let prefix = raw.chars().take(10).collect::<String>();
        let hash = sha256_hex(&raw);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        if let Some(days) = expires_days {
            if !(1..=3650).contains(&days) {
                return Err("Durée d'expiration invalide (1 à 3650 jours)".to_string());
            }
            let offset = format!("+{days} days");
            conn.execute(
                "INSERT INTO access_tokens (user_id, name, token_prefix, token_hash, expires_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now', ?5))",
                params![user_id, clean, prefix, hash, offset],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO access_tokens (user_id, name, token_prefix, token_hash, expires_at)
                 VALUES (?1, ?2, ?3, ?4, NULL)",
                params![user_id, clean, prefix, hash],
            )
            .map_err(|e| e.to_string())?;
        }

        let id = conn.last_insert_rowid();
        let info = conn
            .query_row(
                "SELECT id, name, token_prefix, created_at, last_used_at, expires_at FROM access_tokens WHERE id = ?1",
                params![id],
                |r| {
                    Ok(AccessTokenInfo {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        token_prefix: r.get(2)?,
                        created_at: r.get(3)?,
                        last_used_at: r.get(4)?,
                        expires_at: r.get(5)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        Ok((raw, info))
    }

    pub fn list_access_tokens(&self, user_id: i64) -> Result<Vec<AccessTokenInfo>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, token_prefix, created_at, last_used_at, expires_at
                 FROM access_tokens WHERE user_id = ?1 ORDER BY id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(AccessTokenInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    token_prefix: r.get(2)?,
                    created_at: r.get(3)?,
                    last_used_at: r.get(4)?,
                    expires_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn delete_access_token(&self, user_id: i64, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM access_tokens WHERE id = ?1 AND user_id = ?2",
            params![id, user_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn authenticate_pat(&self, raw_token: &str) -> Result<Option<User>, String> {
        let hash = sha256_hex(raw_token);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let user: Option<User> = conn
            .query_row(
                "SELECT u.id, u.username, u.is_admin, u.created_at
                 FROM access_tokens t JOIN users u ON u.id = t.user_id
                 WHERE t.token_hash = ?1 AND (t.expires_at IS NULL OR t.expires_at > datetime('now'))",
                params![hash],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        is_admin: r.get::<_, i64>(2)? != 0,
                        created_at: r.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if user.is_some() {
            let _ = conn.execute(
                "UPDATE access_tokens SET last_used_at = datetime('now') WHERE token_hash = ?1",
                params![hash],
            );
        }
        Ok(user)
    }

    pub fn add_ssh_key(&self, user_id: i64, title: &str, public_key: &str) -> Result<SshKeyInfo, String> {
        let clean_title = title.trim();
        let clean_key = public_key.trim();
        if clean_title.is_empty() {
            return Err("Titre requis".to_string());
        }
        let fp = ssh_fingerprint(clean_key)?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO ssh_keys (user_id, title, public_key, fingerprint) VALUES (?1, ?2, ?3, ?4)",
            params![user_id, clean_title, clean_key, fp],
        )
        .map_err(|e| format!("Ajout clé SSH impossible (déjà présente ?) : {e}"))?;
        let id = conn.last_insert_rowid();
        conn.query_row(
            "SELECT id, title, fingerprint, created_at FROM ssh_keys WHERE id = ?1",
            params![id],
            |r| {
                Ok(SshKeyInfo {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    fingerprint: r.get(2)?,
                    created_at: r.get(3)?,
                })
            },
        )
        .map_err(|e| e.to_string())
    }

    pub fn list_ssh_keys(&self, user_id: i64) -> Result<Vec<SshKeyInfo>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, fingerprint, created_at FROM ssh_keys WHERE user_id = ?1 ORDER BY id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(SshKeyInfo {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    fingerprint: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn delete_ssh_key(&self, user_id: i64, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM ssh_keys WHERE id = ?1 AND user_id = ?2",
            params![id, user_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn find_user_by_ssh_fingerprint(&self, fingerprint: &str) -> Result<Option<User>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT u.id, u.username, u.is_admin, u.created_at
             FROM ssh_keys k JOIN users u ON u.id = k.user_id
             WHERE k.fingerprint = ?1",
            params![fingerprint],
            |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    is_admin: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_repo(
        &self,
        owner_id: i64,
        name: &str,
        description: &str,
        is_private: bool,
    ) -> Result<RepoRecord, String> {
        let clean = name.trim().trim_end_matches(".git");
        if clean.is_empty()
            || clean.len() > 64
            || clean == "."
            || clean == ".."
            || clean.contains("..")
            || !clean.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err("Nom de dépôt invalide".to_string());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO repositories (owner_id, name, description, is_private) VALUES (?1, ?2, ?3, ?4)",
            params![owner_id, clean, description.trim(), if is_private { 1 } else { 0 }],
        )
        .map_err(|e| format!("Création dépôt impossible: {e}"))?;
        let id = conn.last_insert_rowid();
        drop(conn);
        self.get_repo_by_id(id)?
            .ok_or_else(|| "Dépôt introuvable après création".to_string())
    }

    pub fn get_repo_by_id(&self, id: i64) -> Result<Option<RepoRecord>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT r.id, r.owner_id, u.username, r.name, r.description, r.is_private, r.default_branch, r.pinned, r.created_at
             FROM repositories r JOIN users u ON u.id = r.owner_id
             WHERE r.id = ?1",
            params![id],
            map_repo_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_repo(&self, owner: &str, name: &str) -> Result<Option<RepoRecord>, String> {
        let clean = name.trim().trim_end_matches(".git");
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT r.id, r.owner_id, u.username, r.name, r.description, r.is_private, r.default_branch, r.pinned, r.created_at
             FROM repositories r JOIN users u ON u.id = r.owner_id
             WHERE u.username = ?1 AND r.name = ?2",
            params![owner.trim(), clean],
            map_repo_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_repos_for_user(&self, viewer: Option<&User>) -> Result<Vec<RepoRecord>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT r.id, r.owner_id, u.username, r.name, r.description, r.is_private, r.default_branch, r.pinned, r.created_at
                 FROM repositories r JOIN users u ON u.id = r.owner_id
                 ORDER BY r.pinned DESC, r.id DESC",
            )
            .map_err(|e| e.to_string())?;
        let all = stmt
            .query_map([], map_repo_row)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(all
            .into_iter()
            .filter(|r| !r.is_private || can_read_repo_with_conn(&conn, r, viewer))
            .collect())
    }

    pub fn can_read_repo(&self, repo: &RepoRecord, viewer: Option<&User>) -> bool {
        if !repo.is_private {
            return true;
        }
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        can_read_repo_with_conn(&conn, repo, viewer)
    }

    pub fn can_write_repo(&self, repo: &RepoRecord, user: Option<&User>) -> bool {
        let Some(u) = user else {
            return false;
        };
        if u.is_admin || u.id == repo.owner_id {
            return true;
        }
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM collaborators WHERE repo_id = ?1 AND user_id = ?2 AND role IN ('write', 'admin')",
            params![repo.id, u.id],
            |_| Ok(true),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or(false)
    }

    pub fn update_repo(
        &self,
        repo_id: i64,
        description: Option<&str>,
        is_private: Option<bool>,
        pinned: Option<bool>,
    ) -> Result<RepoRecord, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if let Some(d) = description {
            conn.execute(
                "UPDATE repositories SET description = ?1 WHERE id = ?2",
                params![d.trim(), repo_id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(priv_flag) = is_private {
            conn.execute(
                "UPDATE repositories SET is_private = ?1 WHERE id = ?2",
                params![if priv_flag { 1 } else { 0 }, repo_id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(pin_flag) = pinned {
            conn.execute(
                "UPDATE repositories SET pinned = ?1 WHERE id = ?2",
                params![if pin_flag { 1 } else { 0 }, repo_id],
            )
            .map_err(|e| e.to_string())?;
        }
        drop(conn);
        self.get_repo_by_id(repo_id)?
            .ok_or_else(|| "Dépôt introuvable".to_string())
    }

    pub fn delete_repo(&self, repo_id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM repositories WHERE id = ?1", params![repo_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_user_by_id(&self, user_id: i64) -> Result<Option<User>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, username, is_admin, created_at FROM users WHERE id = ?1",
            params![user_id],
            |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    is_admin: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn verify_user_password(&self, user_id: i64, password: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let hash: Option<String> = conn
            .query_row(
                "SELECT password_hash FROM users WHERE id = ?1",
                params![user_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(hash.is_some_and(|h| verify_password(password, &h)))
    }

    pub fn is_totp_enabled(&self, user_id: i64) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let flag: Option<i64> = conn
            .query_row(
                "SELECT totp_enabled FROM users WHERE id = ?1",
                params![user_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(flag.unwrap_or(0) != 0)
    }

    pub fn get_totp_secret(&self, user_id: i64) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT totp_secret FROM users WHERE id = ?1 AND totp_enabled = 1",
            params![user_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
        .map(|opt| opt.flatten())
    }

    pub fn set_totp_pending_secret(&self, user_id: i64, secret: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE users SET totp_pending_secret = ?1 WHERE id = ?2",
            params![secret, user_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_totp_pending_secret(&self, user_id: i64) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT totp_pending_secret FROM users WHERE id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
        .map(|opt| opt.flatten())
    }

    pub fn enable_totp_with_recovery_codes(
        &self,
        user_id: i64,
        secret: &str,
        recovery_codes: &[String],
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE users SET totp_secret = ?1, totp_pending_secret = NULL, totp_enabled = 1 WHERE id = ?2",
            params![secret, user_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM recovery_codes WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        for code in recovery_codes {
            let normalized = code.trim().replace(['-', ' '], "").to_ascii_uppercase();
            let hash = sha256_hex(&normalized);
            conn.execute(
                "INSERT INTO recovery_codes (user_id, code_hash) VALUES (?1, ?2)",
                params![user_id, hash],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn disable_totp(&self, user_id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE users SET totp_secret = NULL, totp_pending_secret = NULL, totp_enabled = 0 WHERE id = ?1",
            params![user_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM recovery_codes WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn count_recovery_codes(&self, user_id: i64) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM recovery_codes WHERE user_id = ?1",
                params![user_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count.max(0) as usize)
    }

    pub fn consume_recovery_code(&self, user_id: i64, raw_code: &str) -> Result<bool, String> {
        let normalized = raw_code.trim().replace(['-', ' '], "").to_ascii_uppercase();
        if normalized.len() < 6 {
            return Ok(false);
        }
        let hash = sha256_hex(&normalized);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let id: Option<i64> = conn
            .query_row(
                "SELECT id FROM recovery_codes WHERE user_id = ?1 AND code_hash = ?2 LIMIT 1",
                params![user_id, hash],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(code_id) = id {
            conn.execute("DELETE FROM recovery_codes WHERE id = ?1", params![code_id])
                .map_err(|e| e.to_string())?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn record_audit(&self, user_id: Option<i64>, event: &str, ip: &str, detail: &str) {
        let Ok(conn) = self.conn.lock() else {
            return;
        };
        let detail_clean: String = detail.trim().chars().take(200).collect();
        let _ = conn.execute(
            "INSERT INTO audit_logs (user_id, event, ip, detail) VALUES (?1, ?2, ?3, ?4)",
            params![user_id, event.trim(), ip.trim(), detail_clean],
        );
        let _ = conn.execute(
            "DELETE FROM audit_logs WHERE id NOT IN (SELECT id FROM audit_logs ORDER BY id DESC LIMIT 500)",
            [],
        );
    }

    pub fn list_audit_logs(
        &self,
        user_id: i64,
        is_admin: bool,
        limit: usize,
    ) -> Result<Vec<AuditLogEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let lim = limit.clamp(1, 100) as i64;
        if is_admin {
            let mut stmt = conn
                .prepare(
                    "SELECT a.id, u.username, a.event, a.ip, a.detail, a.created_at
                     FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
                     ORDER BY a.id DESC LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(AuditLogEntry {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        event: r.get(2)?,
                        ip: r.get(3)?,
                        detail: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT a.id, u.username, a.event, a.ip, a.detail, a.created_at
                     FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
                     WHERE a.user_id = ?1
                     ORDER BY a.id DESC LIMIT ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![user_id, lim], |r| {
                    Ok(AuditLogEntry {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        event: r.get(2)?,
                        ip: r.get(3)?,
                        detail: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        }
    }
}

fn add_column_if_missing(conn: &Connection, table: &str, column_def: &str) -> Result<(), String> {
    let sql = format!("ALTER TABLE {table} ADD COLUMN {column_def}");
    match conn.execute(&sql, []) {
        Ok(_) => Ok(()),
        Err(e) if e.to_string().contains("duplicate column name") => Ok(()),
        Err(e) => Err(format!("Migration {table}.{column_def}: {e}")),
    }
}

fn can_read_repo_with_conn(conn: &Connection, repo: &RepoRecord, viewer: Option<&User>) -> bool {
    let Some(u) = viewer else {
        return false;
    };
    if u.is_admin || u.id == repo.owner_id {
        return true;
    }
    conn.query_row(
        "SELECT 1 FROM collaborators WHERE repo_id = ?1 AND user_id = ?2",
        params![repo.id, u.id],
        |_| Ok(true),
    )
    .optional()
    .unwrap_or(None)
    .unwrap_or(false)
}

fn map_repo_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RepoRecord> {
    Ok(RepoRecord {
        id: r.get(0)?,
        owner_id: r.get(1)?,
        owner: r.get(2)?,
        name: r.get(3)?,
        description: r.get(4)?,
        is_private: r.get::<_, i64>(5)? != 0,
        default_branch: r.get(6)?,
        pinned: r.get::<_, i64>(7)? != 0,
        created_at: r.get(8)?,
    })
}

fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("Hash mot de passe: {e}"))
}

fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn random_token(prefix: &str) -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("{}_{}", prefix, hex::encode(bytes))
}

pub fn ssh_fingerprint(public_key_line: &str) -> Result<String, String> {
    let mut parts = public_key_line.split_whitespace();
    let _algo = parts
        .next()
        .ok_or_else(|| "Format de clé SSH invalide".to_string())?;
    let b64 = parts
        .next()
        .ok_or_else(|| "Format de clé SSH invalide (corps base64 manquant)".to_string())?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Clé SSH base64 invalide: {e}"))?;
    let digest = Sha256::digest(&decoded);
    let fp = base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest);
    Ok(format!("SHA256:{fp}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_pat_ssh_and_repo_crud() {
        let dir = std::env::temp_dir().join(format!("gitnook-db-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir.join("gitnook.db")).unwrap();

        assert_eq!(db.user_count().unwrap(), 0);
        let admin = db.create_user("jessica", "supersecret", true).unwrap();
        assert!(admin.is_admin);
        assert!(db.authenticate_password("jessica", "supersecret").unwrap().is_some());
        assert!(db.authenticate_password("jessica", "wrong").unwrap().is_none());

        let (raw_pat, info) = db.create_access_token(admin.id, "laptop", Some(30)).unwrap();
        assert!(raw_pat.starts_with("gnp_"));
        assert_eq!(info.name, "laptop");
        assert!(info.expires_at.is_some());
        assert!(db.authenticate_pat(&raw_pat).unwrap().is_some());

        // Expired token cannot authenticate
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO access_tokens (user_id, name, token_prefix, token_hash, expires_at)
                 VALUES (?1, 'expired', 'gnp_exp', ?2, datetime('now', '-1 day'))",
                params![admin.id, sha256_hex("gnp_expired_secret")],
            )
            .unwrap();
        }
        assert!(db.authenticate_pat("gnp_expired_secret").unwrap().is_none());

        // Sessions & revocation
        let s1 = db.create_session_with_meta(admin.id, "1.2.3.4", "Firefox").unwrap();
        let s2 = db.create_session_with_meta(admin.id, "5.6.7.8", "Safari").unwrap();
        assert_eq!(db.list_sessions(admin.id, Some(&s1)).unwrap().len(), 2);
        assert_eq!(db.revoke_other_sessions(admin.id, Some(&s1)).unwrap(), 1);
        assert!(db.get_user_by_session(&s1).unwrap().is_some());
        assert!(db.get_user_by_session(&s2).unwrap().is_none());

        // 2FA & recovery codes
        db.set_totp_pending_secret(admin.id, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
            .unwrap();
        db.enable_totp_with_recovery_codes(
            admin.id,
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
            &["ABCD-1234".to_string(), "EF56-7890".to_string()],
        )
        .unwrap();
        assert!(db.is_totp_enabled(admin.id).unwrap());
        assert_eq!(db.count_recovery_codes(admin.id).unwrap(), 2);
        assert!(db.consume_recovery_code(admin.id, "abcd1234").unwrap());
        assert!(!db.consume_recovery_code(admin.id, "abcd1234").unwrap());
        assert_eq!(db.count_recovery_codes(admin.id).unwrap(), 1);
        db.disable_totp(admin.id).unwrap();
        assert!(!db.is_totp_enabled(admin.id).unwrap());

        // Audit logs
        db.record_audit(Some(admin.id), "login_ok", "1.2.3.4", "jessica");
        let logs = db.list_audit_logs(admin.id, true, 10).unwrap();
        assert_eq!(logs[0].event, "login_ok");

        let fake_key = format!(
            "ssh-ed25519 {} jessica@mac",
            base64::engine::general_purpose::STANDARD.encode(b"test-ssh-key-blob")
        );
        let key_info = db.add_ssh_key(admin.id, "Mac", &fake_key).unwrap();
        assert!(key_info.fingerprint.starts_with("SHA256:"));
        assert!(db
            .find_user_by_ssh_fingerprint(&key_info.fingerprint)
            .unwrap()
            .is_some());

        let repo = db
            .create_repo(admin.id, "arkyl", "Voxel RPG", true)
            .unwrap();
        assert!(db.can_read_repo(&repo, Some(&admin)));
        assert!(!db.can_read_repo(&repo, None));

        assert!(db.create_user("bob", "short", false).is_err());
        assert!(db.create_repo(admin.id, "..", "bad", true).is_err());
        assert!(db.create_repo(admin.id, ".", "bad", true).is_err());
        assert!(db.create_repo(admin.id, "-evil", "bad", true).is_err());
        assert!(db.create_repo(admin.id, ".hidden", "bad", true).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
