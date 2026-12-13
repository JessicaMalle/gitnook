import { useCallback, useEffect, useMemo, useState } from "react";
import {
  FolderGit2,
  Lock,
  LogIn,
  LogOut,
  Monitor,
  Moon,
  Pause,
  Pin,
  Plus,
  Search,
  Settings,
  Sparkles,
  Sun,
  Unlock,
} from "lucide-react";
import { api } from "./api";
import { AccountSettings } from "./components/AccountSettings";
import { AmbientBackdrop } from "./components/AmbientBackdrop";
import { NewRepoModal } from "./components/NewRepoModal";
import { RepoView } from "./components/RepoView";
import type { AuthMeResponse, RepoSummary } from "./types";

type RouteState =
  | { view: "home" }
  | { view: "settings" }
  | { view: "repo"; owner: string; name: string };

export function App() {
  const [meta, setMeta] = useState<AuthMeResponse | null>(null);
  const [repos, setRepos] = useState<RepoSummary[]>([]);
  const [route, setRoute] = useState<RouteState>({ view: "home" });
  const [search, setSearch] = useState("");
  const [newRepoOpen, setNewRepoOpen] = useState(false);
  const [theme, setTheme] = useState<"system" | "light" | "dark">("system");
  const [ambientPaused, setAmbientPaused] = useState<boolean>(() => {
    try {
      const saved = localStorage.getItem("gitnook-ambient-paused");
      if (saved === "true" || saved === "false") return saved === "true";
    } catch {
      // Ignore storage failures
    }
    return window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
  });

  const toggleAmbientPaused = () => {
    setAmbientPaused((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("gitnook-ambient-paused", String(next));
      } catch {
        // Ignore storage failures
      }
      return next;
    });
  };

  const [authUser, setAuthUser] = useState("");
  const [authPass, setAuthPass] = useState("");
  const [authChallenge, setAuthChallenge] = useState<string | null>(null);
  const [auth2faCode, setAuth2faCode] = useState("");
  const [authErr, setAuthErr] = useState("");

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);

  const refresh = useCallback(async () => {
    const me = await api.authMe();
    setMeta(me);
    if (!me.needs_setup) {
      try {
        const list = await api.listRepos();
        setRepos(list);
      } catch {
        setRepos([]);
      }
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleAuthSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!meta) return;
    setAuthErr("");
    try {
      if (meta.needs_setup) {
        await api.setupAdmin(authUser.trim(), authPass);
        setAuthPass("");
        await refresh();
      } else if (authChallenge) {
        await api.verify2fa(authChallenge, auth2faCode.trim());
        setAuthChallenge(null);
        setAuth2faCode("");
        setAuthPass("");
        await refresh();
      } else {
        const res = await api.login(authUser.trim(), authPass);
        if (res.requires_2fa && res.challenge) {
          setAuthChallenge(res.challenge);
          setAuth2faCode("");
          setAuthPass("");
          return;
        }
        setAuthPass("");
        await refresh();
      }
    } catch (err) {
      setAuthErr(err instanceof Error ? err.message : String(err));
    }
  };

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return repos;
    return repos.filter(
      (r) =>
        r.name.toLowerCase().includes(q) ||
        r.description.toLowerCase().includes(q) ||
        r.owner.toLowerCase().includes(q),
    );
  }, [repos, search]);

  const pinnedRepos = filtered.filter((r) => r.pinned);
  const otherRepos = filtered.filter((r) => !r.pinned);

  const cycleTheme = () => {
    const order: Array<"system" | "light" | "dark"> = ["system", "light", "dark"];
    setTheme(order[(order.indexOf(theme) + 1) % order.length]);
  };
  const ThemeIcon = theme === "light" ? Sun : theme === "dark" ? Moon : Monitor;

  return (
    <>
      <AmbientBackdrop paused={ambientPaused} />
      <div className="app-shell">
        <header className="topbar">
        <div className="topbar-inner">
          <button
            type="button"
            className="brand"
            onClick={() => setRoute({ view: "home" })}
          >
            <span className="brand-badge">
              <img src="/nooki-icon.png" alt="GitNook" className="brand-avatar" />
            </span>
            <span>GitNook</span>
            {meta?.version && (
              <span className="version-badge">v{meta.version}</span>
            )}
            <span className="brand-tag" style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
              <Sparkles size={12} style={{ color: "var(--accent-rose)" }} />
              Not GitHub, just enough.
            </span>
          </button>

          <div className="topbar-actions">
            <button
              type="button"
              className="icon-btn"
              title={ambientPaused ? "Activer le fond animé" : "Mettre en pause le fond animé"}
              aria-label={ambientPaused ? "Activer le fond animé" : "Mettre en pause le fond animé"}
              onClick={toggleAmbientPaused}
            >
              {ambientPaused ? <Sparkles size={16} /> : <Pause size={16} />}
            </button>
            <button
              type="button"
              className="icon-btn"
              title={`Thème : ${theme}`}
              onClick={cycleTheme}
            >
              <ThemeIcon size={16} />
            </button>
            {meta?.user && (
              <>
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => setNewRepoOpen(true)}
                >
                  <Plus size={15} />
                  Nouveau dépôt
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  title="Réglages (SSH, Tokens, Utilisateurs)"
                  onClick={() => setRoute({ view: "settings" })}
                >
                  <Settings size={16} />
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  title={`Déconnexion (${meta.user.username})`}
                  onClick={() => {
                    void api.logout().then(() => {
                      setRoute({ view: "home" });
                      return refresh();
                    });
                  }}
                >
                  <LogOut size={16} />
                </button>
              </>
            )}
          </div>
        </div>
      </header>

      {!meta ? (
        <div className="container">Chargement de GitNook…</div>
      ) : meta.needs_setup || (!meta.user && repos.length === 0) ? (
        <div className="auth-wrap">
          <form className="auth-card" onSubmit={(e) => void handleAuthSubmit(e)}>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <img src="/nooki.png" alt="Nooki" className="auth-avatar" />
              <div>
                <h2 style={{ margin: 0, fontSize: 17 }}>
                  {meta.needs_setup
                    ? "Créer le compte admin"
                    : authChallenge
                      ? "Vérification 2FA"
                      : "Connexion à GitNook"}
                </h2>
                <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  {meta.needs_setup
                    ? "Premier démarrage : configure ton utilisateur principal."
                    : authChallenge
                      ? "Entre le code à 6 chiffres de ton application d'authentification (ou un code de secours)."
                      : "Instance privée — connecte-toi pour accéder à tes dépôts."}
                </div>
              </div>
            </div>
            {authErr && <div className="alert-err">{authErr}</div>}
            {authChallenge ? (
              <>
                <input
                  className="input mono"
                  placeholder="Code à 6 chiffres ou XXXX-XXXX"
                  value={auth2faCode}
                  onChange={(e) => setAuth2faCode(e.target.value)}
                  required
                  autoFocus
                />
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={() => {
                      setAuthChallenge(null);
                      setAuth2faCode("");
                      setAuthErr("");
                    }}
                  >
                    Retour
                  </button>
                  <button type="submit" className="btn-primary" style={{ flex: 1 }}>
                    <LogIn size={15} />
                    Valider la connexion
                  </button>
                </div>
              </>
            ) : (
              <>
                <input
                  className="input"
                  placeholder="Nom d'utilisateur"
                  value={authUser}
                  onChange={(e) => setAuthUser(e.target.value)}
                  required
                  autoFocus
                />
                <input
                  type="password"
                  className="input"
                  placeholder="Mot de passe (min. 8 caractères)"
                  value={authPass}
                  onChange={(e) => setAuthPass(e.target.value)}
                  required
                />
                <button type="submit" className="btn-primary">
                  <LogIn size={15} />
                  {meta.needs_setup ? "Initialiser GitNook" : "Se connecter"}
                </button>
              </>
            )}
          </form>
        </div>
      ) : route.view === "settings" && meta.user ? (
        <AccountSettings
          user={meta.user}
          version={meta.version}
          onBack={() => setRoute({ view: "home" })}
        />
      ) : route.view === "repo" ? (
        <RepoView
          owner={route.owner}
          name={route.name}
          meta={meta}
          onBack={() => {
            setRoute({ view: "home" });
            void refresh();
          }}
          onDeleted={() => {
            setRoute({ view: "home" });
            void refresh();
          }}
        />
      ) : (
        <main className="container">
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
            <div style={{ position: "relative", flex: "1 1 280px", maxWidth: 420 }}>
              <Search
                size={15}
                style={{
                  position: "absolute",
                  left: 11,
                  top: "50%",
                  transform: "translateY(-50%)",
                  color: "var(--text-muted)",
                }}
              />
              <input
                className="input"
                style={{ paddingLeft: 34 }}
                placeholder="Rechercher un dépôt…"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>
            {!meta.user && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => setRepos([])}
              >
                <LogIn size={14} />
                Connexion
              </button>
            )}
          </div>

          {pinnedRepos.length > 0 && (
            <section style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12.5, fontWeight: 650, color: "var(--text-secondary)" }}>
                <Pin size={13} style={{ color: "var(--accent)" }} />
                ÉPINGLÉS
              </div>
              <div className="repo-grid">
                {pinnedRepos.map((r) => (
                  <RepoCard
                    key={r.id}
                    repo={r}
                    onOpen={() => setRoute({ view: "repo", owner: r.owner, name: r.name })}
                  />
                ))}
              </div>
            </section>
          )}

          <section style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div style={{ fontSize: 12.5, fontWeight: 650, color: "var(--text-secondary)" }}>
              DÉPÔTS ({filtered.length})
            </div>
            {filtered.length === 0 ? (
              <div className="card card-pad" style={{ color: "var(--text-secondary)" }}>
                Aucun dépôt pour le moment. Clique sur <strong>Nouveau dépôt</strong> pour commencer !
              </div>
            ) : (
              <div className="repo-grid">
                {otherRepos.map((r) => (
                  <RepoCard
                    key={r.id}
                    repo={r}
                    onOpen={() => setRoute({ view: "repo", owner: r.owner, name: r.name })}
                  />
                ))}
              </div>
            )}
          </section>
        </main>
      )}

      <NewRepoModal
        open={newRepoOpen}
        onClose={() => setNewRepoOpen(false)}
        onCreate={async (payload) => {
          const created = await api.createRepo(payload);
          await refresh();
          setRoute({ view: "repo", owner: created.owner, name: created.name });
        }}
      />
      </div>
    </>
  );
}

function RepoCard({ repo, onOpen }: { repo: RepoSummary; onOpen: () => void }) {
  return (
    <button type="button" className="repo-card" onClick={onOpen}>
      <div className="repo-card-head">
        <span className="repo-card-title">
          <FolderGit2 size={16} style={{ color: "var(--accent)" }} />
          {repo.owner}/{repo.name}
        </span>
        <span className="pill">
          {repo.is_private ? <Lock size={11} /> : <Unlock size={11} />}
          {repo.is_private ? "Privé" : "Public"}
        </span>
      </div>
      <p className="repo-card-desc">
        {repo.description || "Aucune description"}
      </p>
      <div className="repo-card-foot">
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {repo.last_commit_message ?? "Dépôt vide"}
        </span>
        <span style={{ flexShrink: 0 }}>{repo.last_commit_date ?? ""}</span>
      </div>
    </button>
  );
}

export default App;
