import { useEffect, useState } from "react";
import {
  Activity,
  ArrowLeft,
  Check,
  Copy,
  KeyRound,
  Laptop,
  Plus,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  UserPlus,
  Users,
} from "lucide-react";
import { api } from "../api";
import type {
  AccessTokenInfo,
  AuditLogEntry,
  SecurityStatusResponse,
  SshKeyInfo,
  TotpSetupResponse,
  UserInfo,
} from "../types";

interface AccountSettingsProps {
  user: UserInfo;
  version?: string;
  onBack: () => void;
}

const EVENT_LABELS: Record<string, { label: string; tone: "ok" | "bad" | "neutral" }> = {
  login_ok: { label: "Connexion réussie", tone: "ok" },
  login_2fa_ok: { label: "Connexion 2FA réussie", tone: "ok" },
  login_recovery_ok: { label: "Connexion (code secours)", tone: "ok" },
  login_fail: { label: "Échec mot de passe", tone: "bad" },
  login_2fa_fail: { label: "Échec code 2FA", tone: "bad" },
  admin_setup: { label: "Initialisation admin", tone: "ok" },
  ssh_auth_ok: { label: "Auth SSH acceptée", tone: "ok" },
  ssh_auth_fail: { label: "Clé SSH rejetée", tone: "bad" },
  ssh_git_read: { label: "Pull/Clone SSH", tone: "neutral" },
  ssh_git_write: { label: "Push SSH", tone: "neutral" },
  git_http_auth_fail: { label: "Échec auth Git HTTP", tone: "bad" },
  git_http_pull: { label: "Pull/Clone HTTP", tone: "neutral" },
  git_http_push: { label: "Push HTTP", tone: "neutral" },
  token_created: { label: "Token HTTP créé", tone: "neutral" },
  token_deleted: { label: "Token HTTP révoqué", tone: "neutral" },
  ssh_key_added: { label: "Clé SSH ajoutée", tone: "neutral" },
  ssh_key_deleted: { label: "Clé SSH supprimée", tone: "neutral" },
  "2fa_enabled": { label: "2FA activée", tone: "ok" },
  "2fa_disabled": { label: "2FA désactivée", tone: "bad" },
  session_revoked: { label: "Session révoquée", tone: "neutral" },
  sessions_revoked_other: { label: "Autres sessions révoquées", tone: "neutral" },
};

function shortDeviceLabel(ua: string): string {
  if (!ua) return "Navigateur inconnu";
  if (ua.includes("Firefox")) return "Firefox";
  if (ua.includes("Edg/")) return "Edge";
  if (ua.includes("Chrome")) return "Chrome / Chromium";
  if (ua.includes("Safari")) return "Safari";
  if (ua.includes("curl") || ua.includes("git/")) return "Client CLI / Git";
  return ua.slice(0, 48);
}

export function AccountSettings({ user, version, onBack }: AccountSettingsProps) {
  const [tokens, setTokens] = useState<AccessTokenInfo[]>([]);
  const [tokenName, setTokenName] = useState("");
  const [tokenExpiresDays, setTokenExpiresDays] = useState<string>("90");
  const [createdToken, setCreatedToken] = useState<string | null>(null);
  const [copiedToken, setCopiedToken] = useState(false);

  const [sshKeys, setSshKeys] = useState<SshKeyInfo[]>([]);
  const [keyTitle, setKeyTitle] = useState("");
  const [keyPublic, setKeyPublic] = useState("");

  const [sec, setSec] = useState<SecurityStatusResponse | null>(null);
  const [totpSetup, setTotpSetup] = useState<TotpSetupResponse | null>(null);
  const [totpCode, setTotpCode] = useState("");
  const [recoveryCodes, setRecoveryCodes] = useState<string[] | null>(null);
  const [copiedRecovery, setCopiedRecovery] = useState(false);

  const [disablePass, setDisablePass] = useState("");
  const [disableCode, setDisableCode] = useState("");
  const [showDisableForm, setShowDisableForm] = useState(false);

  const [users, setUsers] = useState<UserInfo[]>([]);
  const [newUserName, setNewUserName] = useState("");
  const [newUserPass, setNewUserPass] = useState("");
  const [newUserAdmin, setNewUserAdmin] = useState(false);
  const [err, setErr] = useState("");

  const loadAll = async () => {
    try {
      const [t, k, s] = await Promise.all([
        api.listTokens(),
        api.listSshKeys(),
        api.getSecurityStatus(),
      ]);
      setTokens(t);
      setSshKeys(k);
      setSec(s);
      if (user.is_admin) {
        setUsers(await api.listUsers());
      }
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => {
    void loadAll();
  }, [user.is_admin]);

  const handleCreateToken = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!tokenName.trim()) return;
    setErr("");
    try {
      const days = tokenExpiresDays ? Number(tokenExpiresDays) : null;
      const res = await api.createToken(tokenName.trim(), days);
      setCreatedToken(res.token);
      setTokenName("");
      await loadAll();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const handleStart2fa = async () => {
    setErr("");
    setRecoveryCodes(null);
    try {
      const data = await api.setup2fa();
      setTotpSetup(data);
      setTotpCode("");
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const handleEnable2fa = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!totpCode.trim()) return;
    setErr("");
    try {
      const res = await api.enable2fa(totpCode.trim());
      setRecoveryCodes(res.recovery_codes);
      setTotpSetup(null);
      setTotpCode("");
      await loadAll();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const handleDisable2fa = async (e: React.FormEvent) => {
    e.preventDefault();
    setErr("");
    try {
      await api.disable2fa(disablePass, disableCode.trim());
      setDisablePass("");
      setDisableCode("");
      setShowDisableForm(false);
      setRecoveryCodes(null);
      await loadAll();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const handleAddKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!keyTitle.trim() || !keyPublic.trim()) return;
    setErr("");
    try {
      await api.addSshKey(keyTitle.trim(), keyPublic.trim());
      setKeyTitle("");
      setKeyPublic("");
      await loadAll();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const handleCreateUser = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newUserName.trim() || !newUserPass) return;
    setErr("");
    try {
      await api.createUser(newUserName.trim(), newUserPass, newUserAdmin);
      setNewUserName("");
      setNewUserPass("");
      setNewUserAdmin(false);
      await loadAll();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const renderAuditRow = (entry: AuditLogEntry) => {
    const meta = EVENT_LABELS[entry.event] ?? { label: entry.event, tone: "neutral" as const };
    const pillClass =
      meta.tone === "ok"
        ? "pill pill-ok"
        : meta.tone === "bad"
          ? "pill pill-danger"
          : "pill";
    return (
      <div
        key={entry.id}
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 10,
          padding: "7px 10px",
          background: "var(--bg-canvas)",
          borderRadius: 8,
          border: "1px solid var(--border)",
          fontSize: 12.5,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <span className={pillClass}>{meta.label}</span>
          {entry.username && <strong>{entry.username}</strong>}
          {entry.detail && <span className="mono" style={{ color: "var(--text-secondary)" }}>{entry.detail}</span>}
        </div>
        <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
          {entry.ip || "—"} • {entry.created_at}
        </div>
      </div>
    );
  };

  return (
    <div className="container">
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <button type="button" className="btn-secondary" onClick={onBack}>
          <ArrowLeft size={15} />
          Retour aux dépôts
        </button>
        <h2 style={{ margin: 0, fontSize: 18 }}>Réglages & Sécurité ({user.username})</h2>
        {version && <span className="version-badge">v{version}</span>}
      </div>

      {err && <div className="alert-err">{err}</div>}

      {/* Double authentification 2FA / TOTP */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
          <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
            {sec?.totp_enabled ? (
              <ShieldCheck size={17} style={{ color: "var(--success)" }} />
            ) : (
              <ShieldAlert size={17} style={{ color: "var(--warn)" }} />
            )}
            Double authentification (2FA / TOTP)
          </h3>
          {sec && (
            <span className={sec.totp_enabled ? "pill pill-ok" : "pill pill-warn"}>
              {sec.totp_enabled
                ? `Activée (${sec.recovery_codes_remaining} codes de secours)`
                : "Non activée — recommandé"}
            </span>
          )}
        </div>

        <p style={{ margin: 0, fontSize: 12.5, color: "var(--text-secondary)" }}>
          Protège ton compte web avec <strong>Apple Mots de passe</strong>, 1Password, Bitwarden ou Google Authenticator.
          Tes pushs Git continuent de fonctionner avec tes tokens <code>gnp_...</code> ou tes clés SSH.
        </p>

        {recoveryCodes && (
          <div className="alert-ok" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <strong>2FA activée ! Sauvegarde ces 8 codes de secours (affichés une seule fois) :</strong>
              <button
                type="button"
                className="btn-secondary"
                onClick={() => {
                  void navigator.clipboard.writeText(recoveryCodes.join("\n"));
                  setCopiedRecovery(true);
                  setTimeout(() => setCopiedRecovery(false), 2000);
                }}
              >
                {copiedRecovery ? <Check size={14} /> : <Copy size={14} />}
                {copiedRecovery ? "Copiés" : "Tout copier"}
              </button>
            </div>
            <div className="recovery-grid mono">
              {recoveryCodes.map((c) => (
                <span key={c} className="recovery-code">{c}</span>
              ))}
            </div>
          </div>
        )}

        {!sec?.totp_enabled && !totpSetup && (
          <div>
            <button type="button" className="btn-primary" onClick={() => void handleStart2fa()}>
              <ShieldCheck size={15} />
              Activer la 2FA maintenant
            </button>
          </div>
        )}

        {totpSetup && (
          <div style={{ display: "flex", gap: 18, flexWrap: "wrap", alignItems: "center", padding: 14, borderRadius: 10, background: "var(--bg-canvas)", border: "1px solid var(--border)" }}>
            <img
              src={totpSetup.qr_data_uri}
              alt="QR Code 2FA GitNook"
              width={180}
              height={180}
              style={{ borderRadius: 10, background: "#ffffff", padding: 6 }}
            />
            <form onSubmit={(e) => void handleEnable2fa(e)} style={{ flex: "1 1 260px", display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                1. Scanne ce QR code avec ton app d'authentification (ou saisis la clé :{" "}
                <code className="mono">{totpSetup.secret}</code>).
              </div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                2. Entre le code à 6 chiffres généré pour confirmer :
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input mono"
                  placeholder="123456"
                  value={totpCode}
                  onChange={(e) => setTotpCode(e.target.value)}
                  required
                  autoFocus
                />
                <button type="submit" className="btn-primary" style={{ whiteSpace: "nowrap" }}>
                  Confirmer
                </button>
                <button
                  type="button"
                  className="btn-secondary"
                  onClick={() => setTotpSetup(null)}
                >
                  Annuler
                </button>
              </div>
            </form>
          </div>
        )}

        {sec?.totp_enabled && (
          !showDisableForm ? (
            <div>
              <button
                type="button"
                className="btn-danger"
                onClick={() => setShowDisableForm(true)}
              >
                Désactiver la 2FA
              </button>
            </div>
          ) : (
            <form onSubmit={(e) => void handleDisable2fa(e)} style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <input
                type="password"
                className="input"
                style={{ flex: "1 1 180px" }}
                placeholder="Mot de passe actuel"
                value={disablePass}
                onChange={(e) => setDisablePass(e.target.value)}
                required
              />
              <input
                className="input mono"
                style={{ flex: "1 1 160px" }}
                placeholder="Code 2FA ou secours"
                value={disableCode}
                onChange={(e) => setDisableCode(e.target.value)}
                required
              />
              <button type="submit" className="btn-danger">
                Confirmer la désactivation
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={() => setShowDisableForm(false)}
              >
                Annuler
              </button>
            </form>
          )
        )}
      </section>

      {/* Tokens HTTP */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
          <Shield size={17} style={{ color: "var(--accent)" }} />
          Tokens d'accès HTTP (obligatoires sur Git HTTP — mot de passe bloqué)
        </h3>
        {createdToken && (
          <div className="alert-ok" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
            <div>
              <strong>Copie ce token maintenant</strong> (il ne sera plus réaffiché) :{" "}
              <code className="mono">{createdToken}</code>
            </div>
            <button
              type="button"
              className="btn-secondary"
              onClick={() => {
                void navigator.clipboard.writeText(createdToken);
                setCopiedToken(true);
                setTimeout(() => setCopiedToken(false), 2000);
              }}
            >
              {copiedToken ? <Check size={14} /> : <Copy size={14} />}
              {copiedToken ? "Copié" : "Copier"}
            </button>
          </div>
        )}
        <form onSubmit={(e) => void handleCreateToken(e)} style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <input
            className="input"
            style={{ flex: "1 1 220px" }}
            placeholder="Nom du token (ex. MacBook Pro)"
            value={tokenName}
            onChange={(e) => setTokenName(e.target.value)}
          />
          <select
            className="select"
            style={{ width: "auto" }}
            aria-label="Expiration du token"
            value={tokenExpiresDays}
            onChange={(e) => setTokenExpiresDays(e.target.value)}
          >
            <option value="30">Expire dans 30 jours</option>
            <option value="90">Expire dans 90 jours</option>
            <option value="365">Expire dans 1 an</option>
            <option value="">Sans expiration</option>
          </select>
          <button type="submit" className="btn-primary" style={{ whiteSpace: "nowrap" }}>
            <Plus size={15} />
            Créer un token
          </button>
        </form>
        {tokens.map((t) => (
          <div
            key={t.id}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "8px 10px",
              background: "var(--bg-canvas)",
              borderRadius: 8,
              border: "1px solid var(--border)",
            }}
          >
            <div>
              <strong>{t.name}</strong>{" "}
              <span className="mono" style={{ fontSize: 12, color: "var(--text-muted)" }}>
                ({t.token_prefix}…)
              </span>
              <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                {t.expires_at ? `Expire : ${t.expires_at}` : "Sans expiration"}
                {t.last_used_at ? ` • Dernier usage : ${t.last_used_at}` : ""}
              </div>
            </div>
            <button
              type="button"
              className="icon-btn"
              title="Révoquer"
              onClick={() => void api.deleteToken(t.id).then(loadAll)}
            >
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </section>

      {/* Clés SSH */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
          <KeyRound size={17} style={{ color: "var(--accent)" }} />
          Clés SSH
        </h3>
        <form onSubmit={(e) => void handleAddKey(e)} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <input
            className="input"
            placeholder="Titre (ex. Clé perso Mac)"
            value={keyTitle}
            onChange={(e) => setKeyTitle(e.target.value)}
          />
          <textarea
            className="textarea mono"
            placeholder="ssh-ed25519 AAAA... utilisateur@machine"
            value={keyPublic}
            onChange={(e) => setKeyPublic(e.target.value)}
          />
          <div>
            <button type="submit" className="btn-primary">
              <Plus size={15} />
              Ajouter la clé SSH
            </button>
          </div>
        </form>
        {sshKeys.map((k) => (
          <div
            key={k.id}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "8px 10px",
              background: "var(--bg-canvas)",
              borderRadius: 8,
              border: "1px solid var(--border)",
            }}
          >
            <div>
              <strong>{k.title}</strong>
              <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                {k.fingerprint}
              </div>
            </div>
            <button
              type="button"
              className="icon-btn"
              title="Supprimer la clé"
              onClick={() => void api.deleteSshKey(k.id).then(loadAll)}
            >
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </section>

      {/* Sessions actives */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
          <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
            <Laptop size={17} style={{ color: "var(--accent)" }} />
            Sessions actives ({sec?.sessions.length ?? 0})
          </h3>
          {(sec?.sessions.length ?? 0) > 1 && (
            <button
              type="button"
              className="btn-danger"
              onClick={() => void api.revokeOtherSessions().then(loadAll)}
            >
              Déconnecter tous les autres appareils
            </button>
          )}
        </div>
        {sec?.sessions.map((s) => (
          <div
            key={s.session_id}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "8px 10px",
              background: "var(--bg-canvas)",
              borderRadius: 8,
              border: "1px solid var(--border)",
              gap: 10,
            }}
          >
            <div>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <strong>{shortDeviceLabel(s.user_agent)}</strong>
                {s.is_current && <span className="pill pill-accent">Session actuelle</span>}
              </div>
              <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                IP : {s.ip || "inconnue"} • {s.created_at}
              </div>
            </div>
            {!s.is_current && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void api.revokeSession(s.session_id).then(loadAll)}
              >
                Révoquer
              </button>
            )}
          </div>
        ))}
      </section>

      {/* Journal de sécurité */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
          <Activity size={17} style={{ color: "var(--accent)" }} />
          Journal de sécurité (50 derniers événements)
        </h3>
        {!sec || sec.audit_logs.length === 0 ? (
          <div style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
            Aucun événement enregistré pour l'instant.
          </div>
        ) : (
          sec.audit_logs.map(renderAuditRow)
        )}
      </section>

      {/* Admin: Utilisateurs */}
      {user.is_admin && (
        <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
            <Users size={17} style={{ color: "var(--accent)" }} />
            Utilisateurs (sur invitation admin, sans inscription publique)
          </h3>
          <form onSubmit={(e) => void handleCreateUser(e)} style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto auto", gap: 8, alignItems: "center" }}>
            <input
              className="input"
              placeholder="Nom d'utilisateur"
              value={newUserName}
              onChange={(e) => setNewUserName(e.target.value)}
            />
            <input
              type="password"
              className="input"
              placeholder="Mot de passe (min. 8 caractères)"
              value={newUserPass}
              onChange={(e) => setNewUserPass(e.target.value)}
            />
            <label style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: 12.5 }}>
              <input
                type="checkbox"
                checked={newUserAdmin}
                onChange={(e) => setNewUserAdmin(e.target.checked)}
              />
              Admin
            </label>
            <button type="submit" className="btn-primary">
              <UserPlus size={15} />
              Ajouter
            </button>
          </form>
          {users.map((u) => (
            <div
              key={u.id}
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                padding: "8px 10px",
                background: "var(--bg-canvas)",
                borderRadius: 8,
                border: "1px solid var(--border)",
              }}
            >
              <div>
                <strong>{u.username}</strong>{" "}
                {u.is_admin && <span className="pill pill-accent">Admin</span>}
              </div>
              <span style={{ fontSize: 12, color: "var(--text-muted)" }}>{u.created_at}</span>
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
