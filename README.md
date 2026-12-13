# GitNook

> *Not GitHub, just enough.*

Forge Git auto-hébergée en un seul binaire Rust + SQLite + interface web embarquée + serveur SSH intégré.

## Aperçu

**Mode sombre (Tableau de bord)**

![GitNook Dashboard Dark](https://raw.githubusercontent.com/JessicaMalle/gitnook/main/docs/screenshots/dashboard-dark.png)

**Mode clair (Dépôt & README)**

![GitNook Repo Light](https://raw.githubusercontent.com/JessicaMalle/gitnook/main/docs/screenshots/repo-light.png)

## Client Desktop compagnon

- **[GitNook Desktop](https://github.com/JessicaMalle/gitnook-desktop)** : client Git visuel pour macOS (Dock + barre de menus) avec commits IA par modèle léger, synchronisation multi-remotes et liaison en 1 clic à ton serveur GitNook.

## Installation assistée sur VPS Linux (recommandé)

```bash
git clone https://github.com/JessicaMalle/gitnook.git
cd gitnook
./scripts/setup-vps.sh
```

Le script interactif configure tout automatiquement en ~2 minutes :
- Vérifie/installe Docker si besoin
- Configure ton domaine (`git.mon-domaine.fr`) et le port SSH (`2222` par défaut)
- Met en place le **HTTPS automatique via Caddy** (ou génère une config prête pour un Nginx/Caddy/Traefik déjà existant)
- Ouvre les ports `ufw` si tu le souhaites et démarre GitNook

Toutes tes données (base `gitnook.db`, dépôts *bare* dans `repos/`, clé hôte SSH `ssh_host_ed25519` et certificats Caddy) vivent dans un seul dossier `./data`.

## Lancement local (macOS / Linux sans Docker)

```bash
# 1. Compiler le frontend (une fois, ou après modification de web/)
cd web && npm install && npm run build && cd ..

# 2. Compiler et lancer le binaire unique
cargo run --release
```

Ouvre ensuite `http://127.0.0.1:3000` : au premier démarrage, crée ton compte administrateur directement dans l'interface.

## Push en HTTP ou SSH

- **HTTP** : génère un Personal Access Token dans **Réglages → Tokens d'accès HTTP**, puis utilise-le comme mot de passe avec `git push` (ou dans **[GitNook Desktop](https://github.com/JessicaMalle/gitnook-desktop)**).
- **SSH** : ajoute ta clé publique dans **Réglages → Clés SSH**, puis utilise `ssh://git@ton-serveur:2222/user/mon-repo.git`.
