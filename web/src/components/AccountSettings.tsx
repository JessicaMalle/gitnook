import { useEffect, useState } from "react";
import { ArrowLeft, Check, Copy, KeyRound, Plus, Shield, Trash2, UserPlus, Users } from "lucide-react";
import { api } from "../api";
import type { AccessTokenInfo, SshKeyInfo, UserInfo } from "../types";

interface AccountSettingsProps {
  user: UserInfo;
  version?: string;
  onBack: () => void;
}

export function AccountSettings({ user, version, onBack }: AccountSettingsProps) {
  const [tokens, setTokens] = useState<AccessTokenInfo[]>([]);
  const [tokenName, setTokenName] = useState("");
  const [createdToken, setCreatedToken] = useState<string | null>(null);
  const [copiedToken, setCopiedToken] = useState(false);

  const [sshKeys, setSshKeys] = useState<SshKeyInfo[]>([]);
  const [keyTitle, setKeyTitle] = useState("");
  const [keyPublic, setKeyPublic] = useState("");

  const [users, setUsers] = useState<UserInfo[]>([]);
  const [newUserName, setNewUserName] = useState("");
  const [newUserPass, setNewUserPass] = useState("");
  const [newUserAdmin, setNewUserAdmin] = useState(false);
  const [err, setErr] = useState("");

  const loadAll = async () => {
    try {
      const [t, k] = await Promise.all([api.listTokens(), api.listSshKeys()]);
      setTokens(t);
      setSshKeys(k);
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
      const res = await api.createToken(tokenName.trim());
      setCreatedToken(res.token);
      setTokenName("");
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

  return (
    <div className="container">
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <button type="button" className="btn-secondary" onClick={onBack}>
          <ArrowLeft size={15} />
          Retour aux dépôts
        </button>
        <h2 style={{ margin: 0, fontSize: 18 }}>Réglages du compte ({user.username})</h2>
        {version && <span className="version-badge">v{version}</span>}
      </div>

      {err && <div className="alert-err">{err}</div>}

      {/* Tokens HTTP */}
      <section className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: 8 }}>
          <Shield size={17} style={{ color: "var(--accent)" }} />
          Tokens d'accès HTTP (pour git push / GitNook Desktop)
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
        <form onSubmit={(e) => void handleCreateToken(e)} style={{ display: "flex", gap: 8 }}>
          <input
            className="input"
            placeholder="Nom du token (ex. MacBook Pro)"
            value={tokenName}
            onChange={(e) => setTokenName(e.target.value)}
          />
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
