export interface UserInfo {
  id: number;
  username: string;
  is_admin: boolean;
  created_at: string;
}

export interface AuthMeResponse {
  needs_setup: boolean;
  user: UserInfo | null;
  version?: string;
  public_url: string;
  ssh_host: string;
  ssh_port: number;
}

export interface RepoSummary {
  id: number;
  owner: string;
  name: string;
  description: string;
  is_private: boolean;
  default_branch: string;
  pinned: boolean;
  created_at: string;
  last_commit_message: string | null;
  last_commit_date: string | null;
  branches: string[];
  can_write: boolean;
}

export interface TreeEntry {
  mode: string;
  kind: "tree" | "blob" | string;
  hash: string;
  name: string;
  path: string;
}

export interface TreeResponse {
  branch: string;
  path: string;
  entries: TreeEntry[];
  readme_name: string | null;
  readme_content: string | null;
}

export interface BlobResponse {
  branch: string;
  path: string;
  is_binary: boolean;
  size: number;
  content: string;
}

export interface CommitSummary {
  hash: string;
  short_hash: string;
  message: string;
  author: string;
  date_relative: string;
  date_iso: string;
}

export interface AccessTokenInfo {
  id: number;
  name: string;
  token_prefix: string;
  created_at: string;
  last_used_at: string | null;
  expires_at: string | null;
}

export interface SshKeyInfo {
  id: number;
  title: string;
  fingerprint: string;
  created_at: string;
}

export interface LoginResponse {
  user?: UserInfo;
  requires_2fa?: boolean;
  challenge?: string;
}

export interface SessionInfo {
  session_id: string;
  ip: string;
  user_agent: string;
  created_at: string;
  is_current: boolean;
}

export interface AuditLogEntry {
  id: number;
  username: string | null;
  event: string;
  ip: string;
  detail: string;
  created_at: string;
}

export interface SecurityStatusResponse {
  totp_enabled: boolean;
  recovery_codes_remaining: number;
  sessions: SessionInfo[];
  audit_logs: AuditLogEntry[];
}

export interface TotpSetupResponse {
  secret: string;
  otpauth_uri: string;
  qr_data_uri: string;
}
