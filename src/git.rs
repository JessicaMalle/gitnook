use serde::Serialize;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct TreeEntry {
    pub mode: String,
    pub kind: String,
    pub hash: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeResponse {
    pub branch: String,
    pub path: String,
    pub entries: Vec<TreeEntry>,
    pub readme_name: Option<String>,
    pub readme_content: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BlobResponse {
    pub branch: String,
    pub path: String,
    pub is_binary: bool,
    pub size: usize,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommitSummary {
    pub hash: String,
    pub short_hash: String,
    pub message: String,
    pub author: String,
    pub date_relative: String,
    pub date_iso: String,
}

pub fn repo_bare_path(repos_dir: &Path, owner: &str, name: &str) -> PathBuf {
    let clean = name.trim().trim_end_matches(".git");
    repos_dir.join(owner).join(format!("{clean}.git"))
}

fn run_git_bytes(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("Échec lancement git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("git {:?} a échoué", args)
        } else {
            stderr
        })
    }
}

pub fn init_bare_repo(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Création dossier repo: {e}"))?;
    }
    let p_str = path.to_string_lossy().to_string();
    run_git_bytes(&["init", "--bare", "--initial-branch=main", &p_str])?;
    // Allow Smart HTTP pushes cleanly
    run_git_bytes(&["-C", &p_str, "config", "http.receivepack", "true"])?;
    Ok(())
}

fn is_forbidden_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let cgnat = o[0] == 100 && (64..=127).contains(&o[1]);
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || cgnat
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(&IpAddr::V4(mapped));
            }
            let seg = v6.segments();
            let unique_local = (seg[0] & 0xfe00) == 0xfc00;
            let link_local = (seg[0] & 0xffc0) == 0xfe80;
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || unique_local
                || link_local
        }
    }
}

pub fn validate_remote_import_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("URL d'import Git invalide".to_string());
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("Seules les URLs https:// publiques sont autorisées pour l'import".to_string());
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("Hôte d'import Git invalide".to_string());
    }

    let (host, port) = if authority.starts_with('[') {
        let Some(end_bracket) = authority.find(']') else {
            return Err("Hôte IPv6 invalide".to_string());
        };
        let h = &authority[1..end_bracket];
        let after = &authority[end_bracket + 1..];
        let p = if let Some(port_str) = after.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| "Port invalide".to_string())?
        } else if after.is_empty() {
            443
        } else {
            return Err("Hôte d'import invalide".to_string());
        };
        (h, p)
    } else if let Some((h, port_str)) = authority.rsplit_once(':') {
        let p = port_str
            .parse::<u16>()
            .map_err(|_| "Port invalide".to_string())?;
        (h, p)
    } else {
        (authority, 443)
    };

    let host_lower = host.trim().to_ascii_lowercase();
    if host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err("L'import depuis un hôte local ou privé est interdit".to_string());
    }

    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        if is_forbidden_ip(&ip) {
            return Err("L'import depuis une adresse IP privée ou locale est interdit".to_string());
        }
        return Ok(());
    }

    if let Ok(addrs) = (host_lower.as_str(), port).to_socket_addrs() {
        for addr in addrs {
            if is_forbidden_ip(&addr.ip()) {
                return Err("L'import vers une adresse IP privée ou locale est interdit".to_string());
            }
        }
    }

    Ok(())
}

pub fn clone_bare_repo(url: &str, dest: &Path) -> Result<(), String> {
    let trimmed = url.trim();
    validate_remote_import_url(trimmed)?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Création dossier repo: {e}"))?;
    }
    let d_str = dest.to_string_lossy().to_string();
    run_git_bytes(&[
        "-c",
        "protocol.file.allow=never",
        "-c",
        "protocol.ext.allow=never",
        "clone",
        "--bare",
        "--",
        trimmed,
        &d_str,
    ])?;
    run_git_bytes(&["-C", &d_str, "config", "http.receivepack", "true"])?;
    Ok(())
}

pub fn list_branches(bare_path: &Path) -> Vec<String> {
    let p_str = bare_path.to_string_lossy().to_string();
    let Ok(bytes) = run_git_bytes(&[
        "-C",
        &p_str,
        "for-each-ref",
        "--format=%(refname:short)",
        "refs/heads",
    ]) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn resolve_branch(bare_path: &Path, requested: Option<&str>, default_branch: &str) -> String {
    let branches = list_branches(bare_path);
    if let Some(req) = requested {
        if !req.trim().is_empty() && branches.iter().any(|b| b == req) {
            return req.to_string();
        }
    }
    if branches.iter().any(|b| b == default_branch) {
        return default_branch.to_string();
    }
    branches.into_iter().next().unwrap_or_else(|| default_branch.to_string())
}

pub fn last_commit_meta(bare_path: &Path, branch: &str) -> (Option<String>, Option<String>) {
    let p_str = bare_path.to_string_lossy().to_string();
    let Ok(bytes) = run_git_bytes(&["-C", &p_str, "log", "-n1", "--format=%s%x1f%ar", branch]) else {
        return (None, None);
    };
    let line = String::from_utf8_lossy(&bytes);
    let mut parts = line.trim().split('\x1f');
    let msg = parts.next().map(|s| s.to_string()).filter(|s| !s.is_empty());
    let date = parts.next().map(|s| s.to_string()).filter(|s| !s.is_empty());
    (msg, date)
}

pub fn get_tree(bare_path: &Path, branch: &str, subpath: &str) -> Result<TreeResponse, String> {
    if branch.starts_with('-') {
        return Err("Branche invalide".to_string());
    }
    let branches = list_branches(bare_path);
    if branches.is_empty() {
        return Ok(TreeResponse {
            branch: branch.to_string(),
            path: subpath.to_string(),
            entries: Vec::new(),
            readme_name: None,
            readme_content: None,
        });
    }

    let clean_sub = subpath.trim_matches('/');
    let spec = if clean_sub.is_empty() {
        branch.to_string()
    } else {
        format!("{branch}:{clean_sub}")
    };

    let p_str = bare_path.to_string_lossy().to_string();
    let bytes = run_git_bytes(&["-C", &p_str, "ls-tree", &spec])?;
    let text = String::from_utf8_lossy(&bytes);
    let mut entries = Vec::new();
    for line in text.lines() {
        let Some((meta, name)) = line.split_once('\t') else {
            continue;
        };
        let parts: Vec<&str> = meta.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let full_path = if clean_sub.is_empty() {
            name.to_string()
        } else {
            format!("{clean_sub}/{name}")
        };
        entries.push(TreeEntry {
            mode: parts[0].to_string(),
            kind: parts[1].to_string(),
            hash: parts[2].to_string(),
            name: name.to_string(),
            path: full_path,
        });
    }

    // Directories first, then alphabetical
    entries.sort_by(|a, b| match (a.kind.as_str(), b.kind.as_str()) {
        ("tree", "blob") => std::cmp::Ordering::Less,
        ("blob", "tree") => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });

    let mut readme_name = None;
    let mut readme_content = None;
    for entry in &entries {
        if entry.kind == "blob" && entry.name.eq_ignore_ascii_case("readme.md") {
            if let Ok(blob) = get_blob(bare_path, branch, &entry.path) {
                if !blob.is_binary {
                    readme_name = Some(entry.name.clone());
                    readme_content = Some(blob.content);
                }
            }
            break;
        }
    }

    Ok(TreeResponse {
        branch: branch.to_string(),
        path: clean_sub.to_string(),
        entries,
        readme_name,
        readme_content,
    })
}

pub fn get_blob(bare_path: &Path, branch: &str, file_path: &str) -> Result<BlobResponse, String> {
    if branch.starts_with('-') {
        return Err("Branche invalide".to_string());
    }
    let clean = file_path.trim_matches('/');
    let spec = format!("{branch}:{clean}");
    let p_str = bare_path.to_string_lossy().to_string();
    let bytes = run_git_bytes(&["-C", &p_str, "show", &spec])?;
    let size = bytes.len();
    match String::from_utf8(bytes) {
        Ok(content) => Ok(BlobResponse {
            branch: branch.to_string(),
            path: clean.to_string(),
            is_binary: false,
            size,
            content,
        }),
        Err(_) => Ok(BlobResponse {
            branch: branch.to_string(),
            path: clean.to_string(),
            is_binary: true,
            size,
            content: String::new(),
        }),
    }
}

pub fn get_raw_blob(bare_path: &Path, branch: &str, file_path: &str) -> Result<Vec<u8>, String> {
    if branch.starts_with('-') {
        return Err("Branche invalide".to_string());
    }
    let clean = file_path.trim().trim_matches('/');
    if clean.is_empty() || clean.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err("Chemin de fichier invalide".to_string());
    }
    let spec = format!("{branch}:{clean}");
    let p_str = bare_path.to_string_lossy().to_string();
    run_git_bytes(&["-C", &p_str, "show", &spec])
}

pub fn get_commits(bare_path: &Path, branch: &str, limit: usize) -> Result<Vec<CommitSummary>, String> {
    if branch.starts_with('-') {
        return Err("Branche invalide".to_string());
    }
    if list_branches(bare_path).is_empty() {
        return Ok(Vec::new());
    }
    let p_str = bare_path.to_string_lossy().to_string();
    let limit_arg = format!("-n{}", limit.clamp(1, 200));
    let Ok(bytes) = run_git_bytes(&[
        "-C",
        &p_str,
        "log",
        branch,
        &limit_arg,
        "--format=%H%x1f%h%x1f%s%x1f%an%x1f%ar%x1f%aI",
    ]) else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut list = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\x1f').collect();
        if cols.len() < 6 {
            continue;
        }
        list.push(CommitSummary {
            hash: cols[0].to_string(),
            short_hash: cols[1].to_string(),
            message: cols[2].to_string(),
            author: cols[3].to_string(),
            date_relative: cols[4].to_string(),
            date_iso: cols[5].to_string(),
        });
    }
    Ok(list)
}

pub fn get_commit_diff(bare_path: &Path, hash: &str) -> Result<String, String> {
    if !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Hash commit invalide".to_string());
    }
    let p_str = bare_path.to_string_lossy().to_string();
    let bytes = run_git_bytes(&["-C", &p_str, "show", "--stat=120", "--patch", hash])?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_repo_tree_blob_and_commits() {
        let dir = std::env::temp_dir().join(format!("gitnook-git-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bare = dir.join("bare.git");
        let work = dir.join("work");
        init_bare_repo(&bare).unwrap();

        run_git_bytes(&["clone", bare.to_str().unwrap(), work.to_str().unwrap()]).unwrap();
        std::fs::write(work.join("README.md"), "# Hello GitNook\n").unwrap();
        run_git_bytes(&["-C", work.to_str().unwrap(), "checkout", "-b", "main"]).unwrap();
        run_git_bytes(&["-C", work.to_str().unwrap(), "add", "README.md"]).unwrap();
        run_git_bytes(&[
            "-C",
            work.to_str().unwrap(),
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-m",
            "feat: initial readme",
        ])
        .unwrap();
        run_git_bytes(&["-C", work.to_str().unwrap(), "push", "-u", "origin", "main"]).unwrap();

        let tree = get_tree(&bare, "main", "").unwrap();
        assert_eq!(tree.entries.len(), 1);
        assert_eq!(tree.readme_name.as_deref(), Some("README.md"));
        assert!(tree.readme_content.unwrap().contains("Hello GitNook"));

        let commits = get_commits(&bare, "main", 10).unwrap();
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].message, "feat: initial readme");

        let diff = get_commit_diff(&bare, &commits[0].hash).unwrap();
        assert!(diff.contains("+ # Hello GitNook") || diff.contains("+# Hello GitNook"));

        let raw_readme = get_raw_blob(&bare, "main", "README.md").unwrap();
        assert!(String::from_utf8_lossy(&raw_readme).contains("Hello GitNook"));
        assert!(get_raw_blob(&bare, "-bad", "README.md").is_err());
        assert!(get_raw_blob(&bare, "main", "../secret").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsafe_import_urls() {
        for bad in [
            "--upload-pack=sh",
            "file:///etc/passwd",
            "ext::sh -c id",
            "http://127.0.0.1/repo.git",
            "https://127.0.0.1/repo.git",
            "https://169.254.169.254/latest",
            "https://localhost/repo.git",
            "https://10.0.0.1/repo.git",
            "https://user@github.com/org/repo.git",
        ] {
            assert!(
                validate_remote_import_url(bad).is_err(),
                "expected rejection for {bad}"
            );
        }
        assert!(validate_remote_import_url("https://github.com/JessicaMalle/gitnook.git").is_ok());
    }
}
