# Security Policy

## Supported Versions

Security updates are applied to the latest release on the `main` branch.

| Version | Supported          |
| ------- | ------------------ |
| 0.1.x   | :white_check_mark: |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via GitHub:
1. Go to the **Security** tab of this repository.
2. Click **Report a vulnerability** (GitHub Private Vulnerability Reporting).
3. Include steps to reproduce, the affected version, and any potential impact.

## Self-Hosting Recommendations

- Always run GitNook behind HTTPS (e.g. Caddy, Nginx, or Traefik reverse proxy) so session cookies receive the `Secure` attribute and HTTP Access Tokens stay encrypted in transit.
- Keep `./data` permissions restricted (`0700` for data directory, `0600` for SQLite DB and SSH host key) and restrict access to host ports.
- Prefer SSH keys or short-lived HTTP Access Tokens (`gnp_...`) over account passwords in Git remotes.
