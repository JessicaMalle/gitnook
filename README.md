# GitNook

> *Not GitHub, just enough.*

Forge Git auto-hébergée en un seul binaire Rust + SQLite + interface web embarquée + serveur SSH intégré.

## Lancement local (macOS / Linux)

```bash
# 1. Compiler le frontend (une fois, ou après modification de web/)
cd web && npm install && npm run build && cd ..

# 2. Compiler et lancer le binaire unique
cargo run --release
```

Ouvre ensuite `http://127.0.0.1:3000` : au premier démarrage, crée ton compte administrateur directement dans l'interface.

## Déploiement sur VPS Linux (Docker)

```bash
docker compose up -d --build
```

Toutes tes données (base `gitnook.db`, dépôts *bare* dans `repos/`, clé hôte SSH `ssh_host_ed25519`) vivent dans un seul dossier `./data`.

### Exemple avec Caddy (HTTPS automatique)

```caddyfile
git.mon-domaine.fr {
    reverse_proxy 127.0.0.1:3000
}
```

Pense à définir `GITNOOK_PUBLIC_URL=https://git.mon-domaine.fr` et `GITNOOK_SSH_HOST=git.mon-domaine.fr` dans `docker-compose.yml`.

## Push en HTTP ou SSH

- **HTTP** : génère un Personal Access Token dans **Réglages → Tokens d'accès HTTP**, puis utilise-le comme mot de passe avec `git push` (ou dans **GitPilot**).
- **SSH** : ajoute ta clé publique dans **Réglages → Clés SSH**, puis utilise `ssh://git@ton-serveur:2222/user/mon-repo.git`.
