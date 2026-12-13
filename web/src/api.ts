import type {
  AccessTokenInfo,
  AuthMeResponse,
  BlobResponse,
  CommitSummary,
  RepoSummary,
  SshKeyInfo,
  TreeResponse,
  UserInfo,
} from "./types";

async function req<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    credentials: "include",
    headers: {
      "Content-Type": "application/json",
      "X-Requested-With": "GitNook",
      ...(init?.headers ?? {}),
    },
    ...init,
  });
  const text = await res.text();
  let data: unknown = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = text;
  }
  if (!res.ok) {
    const msg =
      typeof data === "object" && data && "error" in data
        ? String((data as { error: unknown }).error)
        : typeof data === "string" && data
          ? data
          : `HTTP ${res.status}`;
    throw new Error(msg);
  }
  return data as T;
}

export const api = {
  authMe: () => req<AuthMeResponse>("/api/auth/me"),
  setupAdmin: (username: string, password: string) =>
    req<{ user: UserInfo }>("/api/auth/setup", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),
  login: (username: string, password: string) =>
    req<{ user: UserInfo }>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),
  logout: () => req<void>("/api/auth/logout", { method: "POST" }),

  listRepos: () => req<RepoSummary[]>("/api/repos"),
  createRepo: (payload: {
    name: string;
    description: string;
    is_private: boolean;
    import_url?: string;
  }) =>
    req<RepoSummary>("/api/repos", {
      method: "POST",
      body: JSON.stringify(payload),
    }),
  getRepo: (owner: string, name: string) =>
    req<RepoSummary>(`/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`),
  updateRepo: (
    owner: string,
    name: string,
    patch: { description?: string; is_private?: boolean; pinned?: boolean },
  ) =>
    req<RepoSummary>(`/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`, {
      method: "PATCH",
      body: JSON.stringify(patch),
    }),
  deleteRepo: (owner: string, name: string) =>
    req<void>(`/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`, {
      method: "DELETE",
    }),

  getTree: (owner: string, name: string, branch?: string, path = "") => {
    const params = new URLSearchParams();
    if (branch) params.set("branch", branch);
    if (path) params.set("path", path);
    return req<TreeResponse>(
      `/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/tree?${params.toString()}`,
    );
  },
  getBlob: (owner: string, name: string, branch: string, path: string) => {
    const params = new URLSearchParams({ branch, path });
    return req<BlobResponse>(
      `/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/blob?${params.toString()}`,
    );
  },
  getCommits: (owner: string, name: string, branch?: string) => {
    const params = new URLSearchParams();
    if (branch) params.set("branch", branch);
    return req<CommitSummary[]>(
      `/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/commits?${params.toString()}`,
    );
  },
  getCommitDiff: (owner: string, name: string, hash: string) =>
    req<{ diff: string }>(
      `/api/repos/${encodeURIComponent(owner)}/${encodeURIComponent(name)}/commits/${encodeURIComponent(hash)}`,
    ),

  listTokens: () => req<AccessTokenInfo[]>("/api/tokens"),
  createToken: (name: string) =>
    req<{ token: string; info: AccessTokenInfo }>("/api/tokens", {
      method: "POST",
      body: JSON.stringify({ name }),
    }),
  deleteToken: (id: number) => req<void>(`/api/tokens/${id}`, { method: "DELETE" }),

  listSshKeys: () => req<SshKeyInfo[]>("/api/ssh-keys"),
  addSshKey: (title: string, public_key: string) =>
    req<SshKeyInfo>("/api/ssh-keys", {
      method: "POST",
      body: JSON.stringify({ title, public_key }),
    }),
  deleteSshKey: (id: number) => req<void>(`/api/ssh-keys/${id}`, { method: "DELETE" }),

  listUsers: () => req<UserInfo[]>("/api/admin/users"),
  createUser: (username: string, password: string, is_admin: boolean) =>
    req<UserInfo>("/api/admin/users", {
      method: "POST",
      body: JSON.stringify({ username, password, is_admin }),
    }),
};
