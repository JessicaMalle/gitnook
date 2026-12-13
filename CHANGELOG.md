# Changelog

All notable changes to **GitNook** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-13

### Added
- Single-binary self-hosted Git forge in Rust (`axum` + embedded `russh` SSH server + `rusqlite` SQLite + `rust-embed` React UI).
- Streaming Git Smart HTTP (`/info/refs`, `/git-upload-pack`, `/git-receive-pack`) with `DefaultBodyLimit::disable()` for large repository pushes.
- Repository management UI: create, pin, toggle public/private, inspect file tree & rendered Markdown README, view commit history & unified diffs, and clone via HTTP or SSH.
- Personal HTTP Access Tokens (`gnp_...`), SSH public key management, and admin user management (invite-only without public registration).
- Rose/violet magical theme with automatic Light / Dark / System mode, **Nooki** mascot avatar & favicon, and an interactive gentle ambient backdrop with pause control.
- Docker multi-stage build with BuildKit dependency caching (`Dockerfile`), Compose stack with optional HTTPS Caddy profile, and interactive VPS setup script (`scripts/setup-vps.sh`).
- Version badge (`vX.Y.Z`) exposed via `/api/health` and `/api/auth/me` and displayed in the web UI, alongside `scripts/bump-version.sh`.
