use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub http_addr: String,
    pub ssh_addr: String,
    pub data_dir: PathBuf,
    pub public_url: String,
    pub ssh_host: String,
    pub ssh_port: u16,
    pub admin_user: Option<String>,
    pub admin_pass: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let http_addr =
            std::env::var("GITNOOK_HTTP_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
        let ssh_addr =
            std::env::var("GITNOOK_SSH_ADDR").unwrap_or_else(|_| "0.0.0.0:2222".to_string());
        let data_dir = PathBuf::from(
            std::env::var("GITNOOK_DATA_DIR").unwrap_or_else(|_| "./data".to_string()),
        );
        let public_url = std::env::var("GITNOOK_PUBLIC_URL").unwrap_or_default();
        let ssh_host = std::env::var("GITNOOK_SSH_HOST").unwrap_or_default();
        let ssh_port = ssh_addr
            .rsplit(':')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(2222);

        let admin_user = std::env::var("GITNOOK_ADMIN_USER")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let admin_pass = std::env::var("GITNOOK_ADMIN_PASS")
            .ok()
            .filter(|s| !s.trim().is_empty());

        Self {
            http_addr,
            ssh_addr,
            data_dir,
            public_url,
            ssh_host,
            ssh_port,
            admin_user,
            admin_pass,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("gitnook.db")
    }

    pub fn repos_dir(&self) -> PathBuf {
        self.data_dir.join("repos")
    }

    pub fn ssh_host_key_path(&self) -> PathBuf {
        self.data_dir.join("ssh_host_ed25519")
    }
}
