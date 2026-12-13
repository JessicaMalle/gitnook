# Changelog

All notable changes to **GitNook** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-14

### Security
- **Two-Factor Authentication (2FA / TOTP)**:
  - Standard RFC 6238 TOTP support compatible with Apple Passwords, 1Password, Bitwarden, and Google Authenticator, with a locally generated SVG QR code and manual secret fallback.
  - 8 single-use recovery codes (`XXXX-XXXX`) hashed with SHA-256 on enable, plus two-step challenge login (`requires_2fa` + `/api/auth/verify-2fa`) with 5-minute TTL.
- **Strict Git HTTP Token Authentication**:
  - Account passwords are no longer accepted on Git Smart HTTP (`/info/refs`, `git-upload-pack`, `git-receive-pack`) — only Personal Access Tokens (`gnp_...`) or SSH keys are permitted.
  - Added optional expiration for Personal Access Tokens (`30`, `90`, `365` days, or no expiration), automatically enforced on both Git HTTP and API auth.
- **Progressive Brute-Force Protection & Fail2ban Logs**:
  - Upgraded IP rate limiter to track failures across Web Login, 2FA verification, Git Smart HTTP, and SSH, escalating bans after 6 failures within 60s (`60s` → `5m` → `30m` → `24h`).
  - Emits structured Fail2ban-ready log lines (`[SECURITY] AUTH_FAIL ...` and `[SECURITY] IP_BLOCKED ...`).

### Added
- **Security Center & Audit Log UI**:
  - Added 2FA setup/disable, token expiration selector, **Active Sessions** inspection with IP/User-Agent metadata and individual or "log out all other devices" revocation, plus a **Security Audit Log** (`audit_logs`, latest 500 events) covering logins, 2FA changes, tokens, SSH keys, and Git HTTP/SSH operations.

## [0.1.1] - 2026-12-13

### Security
- Added HTTP security headers middleware (`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, `Permissions-Policy`, `COOP`, `CORP`, and strict `Content-Security-Policy`) plus CSRF mitigation (`Sec-Fetch-Site: cross-site` rejection & `X-Requested-With: GitNook` check on cookie-authenticated mutations).
- Added per-IP in-memory rate limiting (`8` failures / 60s lockout) across web auth endpoints and Git Smart HTTP authentication.
- Hardened session cookies (`Secure` when served over HTTPS, `Clear-Site-Data: "cookies"` on HTTPS logout, 30-day server-side expiration & purge) and increased minimum password length to `8` characters.
- Protected repository import (`clone_bare_repo`) against SSRF (`https://`-only, blocks private/loopback/link-local IPs) and Git option injection (`protocol.file.allow=never`, `protocol.ext.allow=never`, `--`, `-`-prefixed branches rejected).
- Tightened repo name validation (forbids `.`, `..`, and non-alphanumeric prefixes), enforced `0600` permissions on SQLite DB & SSH host private key, ran container as non-root `gitnook` user via `gosu` entrypoint, and added `SECURITY.md`.

## [0.1.0] - 2026-12-13

### Added
- Single-binary self-hosted Git forge in Rust (`axum` + embedded `russh` SSH server + `rusqlite` SQLite + `rust-embed` React UI).
- Streaming Git Smart HTTP (`/info/refs`, `/git-upload-pack`, `/git-receive-pack`) with `DefaultBodyLimit::disable()` for large repository pushes.
- Repository management UI: create, pin, toggle public/private, inspect file tree & rendered Markdown README, view commit history & unified diffs, and clone via HTTP or SSH.
- Personal HTTP Access Tokens (`gnp_...`), SSH public key management, and admin user management (invite-only without public registration).
- Rose/violet magical theme with automatic Light / Dark / System mode, **Nooki** mascot avatar & favicon, and an interactive gentle ambient backdrop with pause control.
- Docker multi-stage build with BuildKit dependency caching (`Dockerfile`), Compose stack with optional HTTPS Caddy profile, and interactive VPS setup script (`scripts/setup-vps.sh`).
- Version badge (`vX.Y.Z`) exposed via `/api/health` and `/api/auth/me` and displayed in the web UI, alongside `scripts/bump-version.sh`.
