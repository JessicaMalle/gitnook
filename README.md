<div align="center">
  <img src="https://raw.githubusercontent.com/JessicaMalle/gitnook/main/docs/nooki.png" alt="Nooki — GitNook mascot" width="132" />
  <h1>GitNook</h1>
  <p><em>Not GitHub, just enough.</em></p>
</div>

A cozy, self-hosted Git forge in a single Rust binary + SQLite + embedded web UI + built-in SSH server.

## Preview

**Dark Mode (Dashboard)**

![GitNook Dashboard Dark](https://raw.githubusercontent.com/JessicaMalle/gitnook/main/docs/screenshots/dashboard-dark.png)

**Light Mode (Repository & README)**

![GitNook Repo Light](https://raw.githubusercontent.com/JessicaMalle/gitnook/main/docs/screenshots/repo-light.png)

## The Nook Family

- **[GitNook](https://github.com/JessicaMalle/gitnook)** *(this repository)* — *"Not GitHub, just enough."* Self-hosted Git forge in a single Rust binary + SQLite + embedded SSH + Docker.
- **[GitNook Desktop](https://github.com/JessicaMalle/gitnook-desktop)** — Visual macOS Git client (Dock + Menu Bar) with lightweight AI commits, multi-remote sync, and 1-click linking to your GitNook server.
- **[NoteNook](https://github.com/JessicaMalle/notenook)** — Local-first Markdown notes (**Grimoires**), mental dump sanctuary, WYSIWYG editor, and todo lists, synced natively with GitNook or GitHub.

## Guided Linux VPS Setup (Recommended)

```bash
git clone https://github.com/JessicaMalle/gitnook.git
cd gitnook
./scripts/setup-vps.sh
```

The interactive script sets everything up in ~2 minutes:
- Checks or installs Docker if needed
- Configures your domain (e.g. `git.example.com`) and SSH port (`2222` by default)
- Sets up **automatic HTTPS via Caddy** (or generates a ready-to-use config for your existing Nginx/Caddy/Traefik proxy)
- Optionally opens `ufw` firewall ports and starts GitNook

All persistent state (`gitnook.db`, bare repos in `repos/`, SSH host key `ssh_host_ed25519`, and Caddy certificates) lives inside a single `./data` directory.

## Local Run (macOS / Linux without Docker)

```bash
# 1. Build the frontend (once, or after editing web/)
cd web && npm install && npm run build && cd ..

# 2. Build and run the single binary
cargo run --release
```

Then open `http://127.0.0.1:3000`: on first launch, create your admin account directly in the browser.

## Pushing via HTTP or SSH

- **HTTP**: generate a Personal Access Token in **Settings → HTTP Access Tokens**, then use it as your password with `git push` (or in **[GitNook Desktop](https://github.com/JessicaMalle/gitnook-desktop)**).
- **SSH**: add your public key in **Settings → SSH Keys**, then push to `ssh://git@your-server:2222/user/repo.git`.

## Contributing & Sharing

Pull Requests and issues are warmly welcome! If you find GitNook useful, feel free to share it or leave a ⭐. ✨
