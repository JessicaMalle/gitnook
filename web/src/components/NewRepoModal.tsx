import { useEffect, useRef, useState } from "react";
import { FolderGit2, X } from "lucide-react";

interface NewRepoModalProps {
  open: boolean;
  onClose: () => void;
  onCreate: (payload: {
    name: string;
    description: string;
    is_private: boolean;
    import_url?: string;
  }) => Promise<void>;
}

export function NewRepoModal({ open, onClose, onCreate }: NewRepoModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [isPrivate, setIsPrivate] = useState(true);
  const [importUrl, setImportUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setErr("");
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    setErr("");
    try {
      await onCreate({
        name: name.trim(),
        description: description.trim(),
        is_private: isPrivate,
        import_url: importUrl.trim() || undefined,
      });
      setName("");
      setDescription("");
      setImportUrl("");
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialogRef} aria-labelledby="new-repo-title" onClose={onClose}>
      <div className="dialog-head">
        <h1 id="new-repo-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <FolderGit2 size={17} style={{ color: "var(--accent)" }} />
          Nouveau dépôt
        </h1>
        <button type="button" className="icon-btn" onClick={onClose} aria-label="Fermer">
          <X size={16} />
        </button>
      </div>
      <form onSubmit={(e) => void submit(e)}>
        <div className="dialog-body">
          {err && <div className="alert-err">{err}</div>}
          <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
            <span style={{ fontSize: 12.5, fontWeight: 600 }}>Nom du dépôt</span>
            <input
              className="input"
              placeholder="mon-projet"
              value={name}
              onChange={(e) => setName(e.target.value)}
              required
              autoFocus
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
            <span style={{ fontSize: 12.5, fontWeight: 600 }}>Description (optionnel)</span>
            <input
              className="input"
              placeholder="Un projet hébergé tranquillement chez moi"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
            <span style={{ fontSize: 12.5, fontWeight: 600 }}>
              Importer depuis une URL Git (optionnel)
            </span>
            <input
              className="input mono"
              placeholder="https://github.com/user/repo.git"
              value={importUrl}
              onChange={(e) => setImportUrl(e.target.value)}
            />
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={isPrivate}
              onChange={(e) => setIsPrivate(e.target.checked)}
            />
            <span>Dépôt privé (lecture protégée)</span>
          </label>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn-secondary" onClick={onClose}>
            Annuler
          </button>
          <button type="submit" className="btn-primary" disabled={!name.trim() || busy}>
            {busy ? "Création…" : importUrl.trim() ? "Importer & créer" : "Créer le dépôt"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
