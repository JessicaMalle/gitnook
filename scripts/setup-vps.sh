#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DRY_RUN=0
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN=1
fi

BOLD='\033[1m'
DIM='\033[2m'
PINK='\033[38;5;212m'
VIOLET='\033[38;5;141m'
GREEN='\033[38;5;78m'
YELLOW='\033[38;5;221m'
RED='\033[38;5;203m'
NC='\033[0m'

info()  { printf "${VIOLET}▸${NC} %s\n" "$1"; }
ok()    { printf "${GREEN}✓${NC} %s\n" "$1"; }
warn()  { printf "${YELLOW}!${NC} %s\n" "$1"; }
err()   { printf "${RED}✗${NC} %s\n" "$1" >&2; }

prompt_default() {
  local label="$1"
  local default="${2:-}"
  local val=""
  if [[ -n "$default" ]]; then
    read -r -p "$(printf "${BOLD}%s${NC} ${DIM}[%s]${NC}: " "$label" "$default")" val
    printf "%s" "${val:-$default}"
  else
    read -r -p "$(printf "${BOLD}%s${NC}: " "$label")" val
    printf "%s" "$val"
  fi
}

prompt_yes_no() {
  local label="$1"
  local default="${2:-y}"
  local hint="O/n"
  [[ "$default" == "n" ]] && hint="o/N"
  local ans=""
  read -r -p "$(printf "${BOLD}%s${NC} ${DIM}[%s]${NC}: " "$label" "$hint")" ans
  ans="${ans:-$default}"
  case "$ans" in
    y|Y|o|O|yes|YES|oui|OUI) return 0 ;;
    *) return 1 ;;
  esac
}

echo ""
printf "${PINK}${BOLD}  ✦ GitNook — Assistant d'installation VPS${NC}\n"
printf "${DIM}    Not GitHub, just enough.${NC}\n\n"

# 1. Check Docker (skipped in --dry-run)
COMPOSE_CMD="docker compose"
if [[ "$DRY_RUN" -eq 0 ]]; then
  if ! command -v docker >/dev/null 2>&1; then
    if [[ "$(uname -s)" == "Linux" ]]; then
      warn "Docker n'est pas installé sur ce serveur."
      if prompt_yes_no "Installer Docker automatiquement via get.docker.com ?" "y"; then
        curl -fsSL https://get.docker.com | sh
        ok "Docker installé."
      else
        err "Docker est requis pour continuer."
        exit 1
      fi
    else
      err "Docker est requis (installe Docker Desktop ou Docker Engine)."
      exit 1
    fi
  fi

  if docker compose version >/dev/null 2>&1; then
    COMPOSE_CMD="docker compose"
  elif command -v docker-compose >/dev/null 2>&1; then
    COMPOSE_CMD="docker-compose"
  else
    err "Le plugin 'docker compose' est introuvable."
    exit 1
  fi
  ok "Docker détecté ($COMPOSE_CMD)"
else
  info "Mode --dry-run : génération des fichiers sans lancer Docker"
fi

echo ""
info "Configuration réseau & domaine"
DOMAIN="$(prompt_default "Nom de domaine (ex: git.mon-domaine.fr, vide = accès par IP)" "")"
SSH_PORT="$(prompt_default "Port SSH Git" "2222")"

PROXY_MODE="direct"
HTTP_BIND="0.0.0.0:3000"
PUBLIC_URL=""
SSH_HOST=""

rm -f "$ROOT_DIR/docker-compose.override.yml" "$ROOT_DIR/Caddyfile" "$ROOT_DIR/nginx-gitnook.conf"

if [[ -n "$DOMAIN" ]]; then
  SSH_HOST="$DOMAIN"
  echo ""
  printf "${BOLD}Comment veux-tu gérer le HTTPS pour %s ?${NC}\n" "$DOMAIN"
  printf "  ${VIOLET}1)${NC} Caddy intégré dans Docker ${DIM}(recommandé — SSL Let's Encrypt 100%% auto, rien à installer)${NC}\n"
  printf "  ${VIOLET}2)${NC} Reverse-proxy déjà présent sur le VPS ${DIM}(Nginx / Caddy hôte / Traefik / Coolify)${NC}\n"
  printf "  ${VIOLET}3)${NC} Direct sans reverse-proxy ${DIM}(HTTP sur le port 3000)${NC}\n"
  CHOICE="$(prompt_default "Choix" "1")"

  case "$CHOICE" in
    1)
      PROXY_MODE="caddy_docker"
      HTTP_BIND="127.0.0.1:3000"
      PUBLIC_URL="https://${DOMAIN}"
      ;;
    2)
      PROXY_MODE="external_proxy"
      LOCAL_PORT="$(prompt_default "Port local à exposer pour ton reverse-proxy" "3000")"
      HTTP_BIND="127.0.0.1:${LOCAL_PORT}"
      PUBLIC_URL="https://${DOMAIN}"
      ;;
    *)
      PROXY_MODE="direct"
      HTTP_BIND="0.0.0.0:3000"
      PUBLIC_URL="http://${DOMAIN}:3000"
      ;;
  esac
else
  PUBLIC_URL=""
  SSH_HOST=""
fi

echo ""
info "Compte administrateur initial (optionnel — tu peux aussi le créer dans le navigateur)"
ADMIN_USER="$(prompt_default "Nom d'utilisateur admin (laisser vide pour configurer via l'interface)" "")"
ADMIN_PASS=""
if [[ -n "$ADMIN_USER" ]]; then
  while true; do
    read -r -s -p "$(printf "${BOLD}Mot de passe admin (min. 6 caractères)${NC}: ")" ADMIN_PASS
    echo ""
    if [[ ${#ADMIN_PASS} -ge 6 ]]; then
      break
    fi
    warn "Mot de passe trop court (minimum 6 caractères)."
  done
fi

# 2. Write .env
cat > "$ROOT_DIR/.env" <<EOF
GITNOOK_HTTP_BIND=${HTTP_BIND}
GITNOOK_SSH_PORT=${SSH_PORT}
GITNOOK_PUBLIC_URL=${PUBLIC_URL}
GITNOOK_SSH_HOST=${SSH_HOST}
GITNOOK_ADMIN_USER=${ADMIN_USER}
GITNOOK_ADMIN_PASS=${ADMIN_PASS}
EOF
chmod 600 "$ROOT_DIR/.env"
ok "Fichier .env généré"

# 3. Proxy specific files
if [[ "$PROXY_MODE" == "caddy_docker" ]]; then
  cat > "$ROOT_DIR/Caddyfile" <<EOF
${DOMAIN} {
    reverse_proxy gitnook:3000
}
EOF
  cat > "$ROOT_DIR/docker-compose.override.yml" <<EOF
services:
  caddy:
    image: caddy:2-alpine
    container_name: gitnook-caddy
    restart: unless-stopped
    dns:
      - 1.1.1.1
      - 8.8.8.8
    depends_on:
      - gitnook
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - ./data/caddy_data:/data
      - ./data/caddy_config:/config
EOF
  ok "Caddyfile et docker-compose.override.yml générés (HTTPS automatique)"
elif [[ "$PROXY_MODE" == "external_proxy" ]]; then
  TARGET_ADDR="${HTTP_BIND}"
  cat > "$ROOT_DIR/nginx-gitnook.conf" <<EOF
server {
    listen 80;
    server_name ${DOMAIN};

    client_max_body_size 0;

    location / {
        proxy_pass http://${TARGET_ADDR};
        proxy_set_header Host \$host;
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
    }
}
EOF
  ok "Exemple Nginx écrit dans nginx-gitnook.conf (et pour Caddy hôte : ${DOMAIN} { reverse_proxy ${TARGET_ADDR} })"
fi

# 4. Firewall helper (ufw)
if [[ "$DRY_RUN" -eq 0 ]] && command -v ufw >/dev/null 2>&1; then
  if ufw status 2>/dev/null | grep -q "Status: active"; then
    if prompt_yes_no "Pare-feu UFW actif détecté : ouvrir les ports nécessaires ?" "y"; then
      if [[ "$PROXY_MODE" == "caddy_docker" ]] || [[ "$PROXY_MODE" == "external_proxy" ]]; then
        ufw allow 80/tcp >/dev/null || true
        ufw allow 443/tcp >/dev/null || true
      else
        ufw allow 3000/tcp >/dev/null || true
      fi
      ufw allow "${SSH_PORT}/tcp" >/dev/null || true
      ok "Règles UFW mises à jour"
    fi
  fi
fi

# 5. Start stack
if [[ "$DRY_RUN" -eq 0 ]]; then
  echo ""
  info "Construction et démarrage de GitNook (le 1er build Rust dure ~2-3 min)..."
  $COMPOSE_CMD up -d --build

  info "Vérification de santé..."
  LOCAL_PORT="${HTTP_BIND##*:}"
  for _ in $(seq 1 45); do
    if curl -sf "http://127.0.0.1:${LOCAL_PORT}/api/health" >/dev/null 2>&1; then
      break
    fi
    sleep 1
  done
  ok "GitNook est en ligne !"
fi

echo ""
printf "${PINK}${BOLD}  ✦ Résumé de ton instance GitNook${NC}\n"
if [[ -n "$PUBLIC_URL" ]]; then
  printf "  • Interface Web  : ${BOLD}%s${NC}\n" "$PUBLIC_URL"
  printf "  • Clone HTTP     : ${DIM}%s/<user>/<repo>.git${NC}\n" "$PUBLIC_URL"
  printf "  • Clone SSH      : ${DIM}ssh://git@%s:%s/<user>/<repo>.git${NC}\n" "$SSH_HOST" "$SSH_PORT"
else
  printf "  • Interface Web  : ${BOLD}http://<IP_DU_VPS>:3000${NC}\n"
  printf "  • Clone SSH      : ${DIM}ssh://git@<IP_DU_VPS>:%s/<user>/<repo>.git${NC}\n" "$SSH_PORT"
fi
printf "  • Données        : ${DIM}%s/data${NC} (tout sauvegarder ici)\n\n" "$ROOT_DIR"
