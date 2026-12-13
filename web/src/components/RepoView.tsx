import { useEffect, useMemo, useState } from "react";
import DOMPurify from "dompurify";
import { marked } from "marked";
import {
  ArrowLeft,
  BookOpen,
  Check,
  Code2,
  Copy,
  FileCode2,
  Folder,
  GitBranch,
  GitCommitHorizontal,
  History,
  Lock,
  Pin,
  Settings,
  Trash2,
  Unlock,
} from "lucide-react";
import { api } from "../api";
import type {
  AuthMeResponse,
  BlobResponse,
  CommitSummary,
  RepoSummary,
  TreeResponse,
} from "../types";

interface RepoViewProps {
  owner: string;
  name: string;
  meta: AuthMeResponse;
  onBack: () => void;
  onDeleted: () => void;
}

type RepoTab = "code" | "history" | "settings";

function resolveRepoRelPath(baseDir: string, rel: string): string {
  const cleanRel = rel.split(/[?#]/)[0].trim();
  const segments = cleanRel.startsWith("/")
    ? cleanRel.split("/")
    : [...(baseDir ? baseDir.split("/") : []), ...cleanRel.split("/")];
  const out: string[] = [];
  for (const seg of segments) {
    if (!seg || seg === ".") continue;
    if (seg === "..") {
      out.pop();
    } else {
      out.push(seg);
    }
  }
  return out.join("/");
}

function isImagePath(filePath: string): boolean {
  return /\.(png|jpe?g|gif|webp|avif|ico|svg)$/i.test(filePath);
}

export function RepoView({ owner, name, meta, onBack, onDeleted }: RepoViewProps) {
  const [repo, setRepo] = useState<RepoSummary | null>(null);
  const [tab, setTab] = useState<RepoTab>("code");
  const [branch, setBranch] = useState<string>("");
  const [path, setPath] = useState<string>("");
  const [tree, setTree] = useState<TreeResponse | null>(null);
  const [blob, setBlob] = useState<BlobResponse | null>(null);
  const [commits, setCommits] = useState<CommitSummary[]>([]);
  const [selectedCommit, setSelectedCommit] = useState<CommitSummary | null>(null);
  const [commitDiff, setCommitDiff] = useState<string>("");

  const [cloneProto, setCloneProto] = useState<"http" | "ssh">("http");
  const [copiedClone, setCopiedClone] = useState(false);

  const [editDesc, setEditDesc] = useState("");
  const [editPrivate, setEditPrivate] = useState(true);
  const [editPinned, setEditPinned] = useState(false);
  const [err, setErr] = useState("");

  const loadRepo = async () => {
    try {
      const data = await api.getRepo(owner, name);
      setRepo(data);
      setEditDesc(data.description);
      setEditPrivate(data.is_private);
      setEditPinned(data.pinned);
      setBranch((prev) => prev || data.default_branch);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => {
    setPath("");
    setBlob(null);
    setSelectedCommit(null);
    void loadRepo();
  }, [owner, name]);

  useEffect(() => {
    if (!repo) return;
    if (tab === "code" && !blob) {
      api
        .getTree(owner, name, branch || undefined, path)
        .then(setTree)
        .catch((e) => setErr(e instanceof Error ? e.message : String(e)));
    } else if (tab === "history") {
      api
        .getCommits(owner, name, branch || undefined)
        .then(setCommits)
        .catch((e) => setErr(e instanceof Error ? e.message : String(e)));
    }
  }, [repo, tab, branch, path, blob, owner, name]);

  const readmeHtml = useMemo(() => {
    if (!tree?.readme_content) return "";
    const rawHtml = marked.parse(tree.readme_content, { async: false });
    const sanitized = DOMPurify.sanitize(typeof rawHtml === "string" ? rawHtml : "");
    const activeBranch = branch || tree.branch || repo?.default_branch || "main";
    const baseDir = path.trim();

    return sanitized.replace(
      /<img\b([^>]*?\bsrc=)(["'])([^"']+)\2([^>]*)>/gi,
      (full, pre: string, quote: string, src: string, post: string) => {
        const trimmed = src.trim();
        if (
          !trimmed ||
          /^(?:https?:|data:|blob:|\/api\/)/i.test(trimmed) ||
          trimmed.startsWith("//")
        ) {
          return full;
        }
        const resolved = resolveRepoRelPath(baseDir, trimmed);
        if (!resolved) return full;
        const rawUrl = `/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/raw?branch=${encodeURIComponent(activeBranch)}&path=${encodeURIComponent(resolved)}`;
        return `<img${pre}${quote}${rawUrl}${quote}${post}>`;
      },
    );
  }, [tree?.readme_content, tree?.branch, owner, name, branch, repo?.default_branch, path]);

  const cloneUrl = useMemo(() => {
    const origin = meta.public_url || window.location.origin;
    if (cloneProto === "http") {
      return `${origin.replace(/\/$/, "")}/${owner}/${name}.git`;
    }
    const sshHost = meta.ssh_host || window.location.hostname;
    if (meta.ssh_port === 22) {
      return `git@${sshHost}:${owner}/${name}.git`;
    }
    return `ssh://git@${sshHost}:${meta.ssh_port}/${owner}/${name}.git`;
  }, [cloneProto, meta, owner, name]);

  const breadcrumbs = useMemo(() => {
    const parts = path ? path.split("/").filter(Boolean) : [];
    return parts.map((p, idx) => ({
      label: p,
      full: parts.slice(0, idx + 1).join("/"),
    }));
  }, [path]);

  const openEntry = async (kind: string, entryPath: string) => {
    if (kind === "tree") {
      setBlob(null);
      setPath(entryPath);
    } else {
      const activeBranch = branch || repo?.default_branch || "main";
      const res = await api.getBlob(owner, name, activeBranch, entryPath);
      setBlob(res);
    }
  };

  const inspectCommit = async (c: CommitSummary) => {
    setSelectedCommit(c);
    const res = await api.getCommitDiff(owner, name, c.hash);
    setCommitDiff(res.diff);
  };

  const saveSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    const updated = await api.updateRepo(owner, name, {
      description: editDesc,
      is_private: editPrivate,
      pinned: editPinned,
    });
    setRepo(updated);
  };

  return (
    <div className="container">
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <button type="button" className="btn-secondary" onClick={onBack}>
            <ArrowLeft size={15} />
            Dépôts
          </button>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <h2 style={{ margin: 0, fontSize: 18 }}>
                {owner} / {name}
              </h2>
              {repo && (
                <span className="pill">
                  {repo.is_private ? <Lock size={11} /> : <Unlock size={11} />}
                  {repo.is_private ? "Privé" : "Public"}
                </span>
              )}
            </div>
            {repo?.description && (
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                {repo.description}
              </div>
            )}
          </div>
        </div>

        <div className="clone-box">
          <button
            type="button"
            className={`tab-pill ${cloneProto === "http" ? "active" : ""}`}
            style={{ padding: "3px 8px", fontSize: 12 }}
            onClick={() => setCloneProto("http")}
          >
            HTTP
          </button>
          <button
            type="button"
            className={`tab-pill ${cloneProto === "ssh" ? "active" : ""}`}
            style={{ padding: "3px 8px", fontSize: 12 }}
            onClick={() => setCloneProto("ssh")}
          >
            SSH
          </button>
          <input className="clone-input" readOnly value={cloneUrl} aria-label="URL de clonage" />
          <button
            type="button"
            className="icon-btn"
            style={{ width: 28, height: 28 }}
            title="Copier l'URL"
            onClick={() => {
              void navigator.clipboard.writeText(cloneUrl);
              setCopiedClone(true);
              setTimeout(() => setCopiedClone(false), 1800);
            }}
          >
            {copiedClone ? <Check size={14} style={{ color: "var(--success)" }} /> : <Copy size={14} />}
          </button>
        </div>
      </div>

      {err && <div className="alert-err">{err}</div>}

      <div className="tabs-bar">
        <button
          type="button"
          className={`tab-pill ${tab === "code" ? "active" : ""}`}
          onClick={() => {
            setTab("code");
            setSelectedCommit(null);
          }}
        >
          <Code2 size={15} />
          Code
        </button>
        <button
          type="button"
          className={`tab-pill ${tab === "history" ? "active" : ""}`}
          onClick={() => setTab("history")}
        >
          <History size={15} />
          Historique
        </button>
        {repo?.can_write && (
          <button
            type="button"
            className={`tab-pill ${tab === "settings" ? "active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <Settings size={15} />
            Réglages
          </button>
        )}

        {repo && repo.branches.length > 0 && tab !== "settings" && (
          <div style={{ marginLeft: "auto", display: "flex", alignItems: "center", gap: 6 }}>
            <GitBranch size={14} style={{ color: "var(--text-muted)" }} />
            <select
              className="select"
              style={{ width: "auto", padding: "5px 10px" }}
              value={branch}
              onChange={(e) => {
                setBranch(e.target.value);
                setBlob(null);
                setPath("");
              }}
            >
              {repo.branches.map((b) => (
                <option key={b} value={b}>
                  {b}
                </option>
              ))}
            </select>
          </div>
        )}
      </div>

      {tab === "code" && (
        <>
          <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 13 }}>
            <button
              type="button"
              style={{ fontWeight: 600, color: "var(--accent)" }}
              onClick={() => {
                setBlob(null);
                setPath("");
              }}
            >
              {name}
            </button>
            {breadcrumbs.map((b) => (
              <span key={b.full} style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <span style={{ color: "var(--text-muted)" }}>/</span>
                <button
                  type="button"
                  style={{ color: "var(--accent)" }}
                  onClick={() => {
                    setBlob(null);
                    setPath(b.full);
                  }}
                >
                  {b.label}
                </button>
              </span>
            ))}
            {blob && (
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <span style={{ color: "var(--text-muted)" }}>/</span>
                <strong>{blob.path.split("/").pop()}</strong>
              </span>
            )}
          </div>

          {blob ? (
            <div className="card">
              <div
                style={{
                  padding: "10px 14px",
                  borderBottom: "1px solid var(--border)",
                  display: "flex",
                  justifyContent: "space-between",
                  fontSize: 12.5,
                }}
              >
                <span className="mono">{blob.path}</span>
                <span style={{ color: "var(--text-muted)" }}>{blob.size} octets</span>
              </div>
              {blob.is_binary ? (
                isImagePath(blob.path) ? (
                  <div className="blob-image-wrap">
                    <img
                      src={`/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/raw?branch=${encodeURIComponent(blob.branch)}&path=${encodeURIComponent(blob.path)}`}
                      alt={blob.path}
                      className="blob-image-preview"
                    />
                  </div>
                ) : (
                  <div className="card-pad" style={{ color: "var(--text-secondary)" }}>
                    Fichier binaire ({blob.size} octets).
                  </div>
                )
              ) : (
                <div style={{ overflowX: "auto" }}>
                  <table className="code-table">
                    <tbody>
                      {blob.content.split("\n").map((line, i) => (
                        <tr key={i}>
                          <td className="code-num">{i + 1}</td>
                          <td className="code-line">{line}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          ) : tree && tree.entries.length === 0 ? (
            <div className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ fontWeight: 650 }}>Dépôt vide — prêt pour ton premier push</div>
              <pre className="mono" style={{ margin: 0, padding: 12, background: "var(--bg-canvas)", borderRadius: 8, overflowX: "auto", fontSize: 12.5 }}>
                {`git remote add origin ${cloneUrl}\ngit branch -M main\ngit push -u origin main`}
              </pre>
            </div>
          ) : (
            <>
              <div className="card">
                {path && (
                  <button
                    type="button"
                    className="tree-row"
                    onClick={() => {
                      const parent = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
                      setPath(parent);
                    }}
                  >
                    <Folder size={15} style={{ color: "var(--accent)" }} />
                    <span>..</span>
                  </button>
                )}
                {tree?.entries.map((entry) => (
                  <button
                    key={entry.path}
                    type="button"
                    className="tree-row"
                    onClick={() => void openEntry(entry.kind, entry.path)}
                  >
                    {entry.kind === "tree" ? (
                      <Folder size={15} style={{ color: "var(--accent)" }} />
                    ) : (
                      <FileCode2 size={15} style={{ color: "var(--text-muted)" }} />
                    )}
                    <span>{entry.name}</span>
                  </button>
                ))}
              </div>

              {readmeHtml && (
                <div className="card">
                  <div
                    style={{
                      padding: "10px 16px",
                      borderBottom: "1px solid var(--border)",
                      display: "flex",
                      alignItems: "center",
                      gap: 7,
                      fontWeight: 600,
                      fontSize: 13,
                    }}
                  >
                    <BookOpen size={15} style={{ color: "var(--accent)" }} />
                    {tree?.readme_name}
                  </div>
                  <div
                    className="markdown-body"
                    dangerouslySetInnerHTML={{ __html: readmeHtml }}
                  />
                </div>
              )}
            </>
          )}
        </>
      )}

      {tab === "history" && (
        <div style={{ display: "grid", gridTemplateColumns: selectedCommit ? "340px 1fr" : "1fr", gap: 14 }}>
          <div className="card">
            {commits.length === 0 ? (
              <div className="card-pad" style={{ color: "var(--text-secondary)" }}>
                Aucun commit sur cette branche.
              </div>
            ) : (
              commits.map((c) => (
                <button
                  key={c.hash}
                  type="button"
                  className="tree-row"
                  style={{
                    background:
                      selectedCommit?.hash === c.hash ? "var(--accent-soft)" : undefined,
                    flexDirection: "column",
                    alignItems: "flex-start",
                    gap: 3,
                  }}
                  onClick={() => void inspectCommit(c)}
                >
                  <div style={{ fontWeight: 600, display: "flex", alignItems: "center", gap: 7 }}>
                    <GitCommitHorizontal size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                    <span>{c.message}</span>
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)", display: "flex", gap: 8 }}>
                    <span className="mono">{c.short_hash}</span>
                    <span>{c.author}</span>
                    <span>{c.date_relative}</span>
                  </div>
                </button>
              ))
            )}
          </div>

          {selectedCommit && (
            <div className="card" style={{ overflowX: "auto" }}>
              <div
                style={{
                  padding: "10px 14px",
                  borderBottom: "1px solid var(--border)",
                  fontWeight: 600,
                }}
              >
                {selectedCommit.short_hash} — {selectedCommit.message}
              </div>
              <table className="code-table">
                <tbody>
                  {commitDiff.split("\n").map((line, i) => {
                    const cls = line.startsWith("+") && !line.startsWith("+++")
                      ? "diff-add"
                      : line.startsWith("-") && !line.startsWith("---")
                        ? "diff-del"
                        : line.startsWith("@@")
                          ? "diff-hunk"
                          : "";
                    return (
                      <tr key={i} className={cls}>
                        <td className="code-line">{line}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {tab === "settings" && repo?.can_write && (
        <div className="card card-pad" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <form onSubmit={(e) => void saveSettings(e)} style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <span style={{ fontSize: 12.5, fontWeight: 600 }}>Description</span>
              <input
                className="input"
                value={editDesc}
                onChange={(e) => setEditDesc(e.target.value)}
              />
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <input
                type="checkbox"
                checked={editPrivate}
                onChange={(e) => setEditPrivate(e.target.checked)}
              />
              <span>Dépôt privé</span>
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <input
                type="checkbox"
                checked={editPinned}
                onChange={(e) => setEditPinned(e.target.checked)}
              />
              <Pin size={14} />
              <span>Épingler en haut de l'accueil</span>
            </label>
            <div>
              <button type="submit" className="btn-primary">
                Enregistrer les modifications
              </button>
            </div>
          </form>

          <div style={{ borderTop: "1px solid var(--border)", paddingTop: 14, display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div>
              <strong style={{ color: "var(--danger)" }}>Supprimer ce dépôt</strong>
              <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                Supprime définitivement les fichiers Git sur le disque et les métadonnées.
              </div>
            </div>
            <button
              type="button"
              className="btn-danger"
              onClick={() => {
                if (window.confirm(`Supprimer définitivement ${owner}/${name} ?`)) {
                  void api.deleteRepo(owner, name).then(onDeleted);
                }
              }}
            >
              <Trash2 size={14} />
              Supprimer
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
