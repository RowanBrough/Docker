// Small wrapper around fetch for the Rust API, plus the shapes it returns.

export type Role = 'owner' | 'creator' | 'player'

export interface User {
  id: string
  username: string
  role: Role
  display_name: string | null
  avatar_url: string | null
  disabled_features?: string[]
}
export interface UserRow extends Omit<User, 'avatar_url' | 'disabled_features'> {
  created_at: string
  avatar: string | null
  max_servers: number | null
  max_running: number | null
  server_count: number
  disabled_features: string
  /** true = their own feature switches; false = they follow the default. */
  features_override: boolean
  suspended: boolean
  sessions: number
  invited_by: string | null
  invited_by_name: string | null
  /** Whether you may change this account (owner: anyone; creator: people they invited). */
  can_manage: boolean
}

/** Features the owner can switch off for a creator. */
export const FEATURES: { key: string; label: string; hint: string }[] = [
  { key: 'files', label: 'File manager', hint: 'Browse, upload and edit server files' },
  { key: 'console', label: 'Console commands', hint: 'Type commands into the server console' },
  { key: 'edit', label: 'Edit settings', hint: 'Change startup settings after creating' },
  { key: 'delete', label: 'Delete servers', hint: 'Remove their own servers' },
  { key: 'backups', label: 'Backups', hint: 'Make, download and restore backups' },
  { key: 'invites', label: 'Invite people', hint: 'Make invite links for new creators and players. Turning this off cancels their unused links.' },
]

/** What the owner or creator can let a member do on one server. */
export const MEMBER_PERMS: { key: string; label: string }[] = [
  { key: 'start', label: 'Start' },
  { key: 'stop', label: 'Stop' },
  { key: 'restart', label: 'Restart' },
  { key: 'save', label: 'Save' },
  { key: 'logs', label: 'See console' },
  { key: 'console', label: 'Send commands' },
]

export interface Member {
  id: string
  perms: string
  username: string
  role: Role
  display_name: string | null
  avatar: string | null
}

export interface BackupInfo { name: string; size: number; created_at: string; reason: string }
export interface BackupSettings { interval_hours: number; keep: number; deleted_keep_days: number }

export interface AuditEntry {
  id: number
  at: string
  action: string
  detail: string
  user_id: string | null
  user_name: string | null
  user_avatar: string | null
  server_id: string | null
  server_name: string | null
}
/** null = unlimited (or, for a person's override, "use the default"). */
export interface Limits { max_servers: number | null; max_running: number | null }
/** Defaults for every creator: limits plus features switched off. */
export interface CreatorDefaults extends Limits { disabled_features: string[] }
export interface MyLimits { limits: Limits; servers: number; running: number }
export interface Invite { token: string; role: Role; expires_at: string; created_by?: string; created_by_name?: string | null }

export interface SettingDef {
  key: string
  label: string
  type: 'string' | 'number' | 'boolean' | 'select' | 'list'
  default?: unknown
  description?: string
  options?: string[]
  options_from?: string
  show_if?: Record<string, string[]>
  required?: boolean
}

export interface Template {
  id: string
  name: string
  description: string
  picture?: string | null
  source: { image?: string; steamcmd?: { app_id: number } }
  settings: SettingDef[]
}

export interface Server {
  id: string
  name: string
  template_id: string
  template_name: string
  owner_id: string
  owner_name: string
  owner_avatar: string | null
  state: 'installing' | 'ready' | 'error'
  state_message: string
  status: string
  ports: { name: string; protocol: string; host: number }[]
  settings: Record<string, unknown>
  created_at: string
  can_control: boolean
  can_manage: boolean
  has_save: boolean
  connect_code: string | null
  config_files: string[]
  perms: string[]
  has_console: boolean
}

export interface FileEntry { name: string; is_dir: boolean; size: number; modified: number }

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(`/api${path}`, {
    method,
    headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: 'same-origin',
  })
  const text = await res.text()
  const data = text ? JSON.parse(text) : undefined
  if (!res.ok) throw new ApiError(res.status, data?.error ?? res.statusText)
  return data as T
}

export const api = {
  get: <T>(path: string) => request<T>('GET', path),
  post: <T>(path: string, body?: unknown) => request<T>('POST', path, body ?? {}),
  patch: <T>(path: string, body: unknown) => request<T>('PATCH', path, body),
  put: <T>(path: string, body: unknown) => request<T>('PUT', path, body),
  del: <T>(path: string) => request<T>('DELETE', path),
}

/** WebSocket URL for a path under /api, matching http/https. */
export function wsUrl(path: string): string {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${proto}//${location.host}/api${path}`
}

/** One [cpu %, memory bytes] reading; history is oldest first, every 5 seconds. */
export type Sample = [number, number]

export interface SystemStats {
  cpus: number
  cpu_percent: number
  memory_total: number
  memory_used: number
  disk_total: number
  disk_used: number
  servers_disk: number
  host_os: string
  docker_version: string
  history: Sample[]
}

export interface ServerStats {
  running: boolean
  cpu_percent: number
  memory_used: number
  memory_limit: number | null
  disk_used: number
  history: Sample[]
  players: { online: number; max: number | null } | null
}

export interface Stats {
  system: SystemStats | null
  servers: Record<string, ServerStats>
}

export type FeedbackKind = 'game' | 'bug' | 'idea' | 'other'
export type FeedbackStatus = 'open' | 'planned' | 'in_progress' | 'done' | 'declined'

export interface FeedbackItem {
  id: string
  kind: FeedbackKind
  title: string
  body: string
  status: FeedbackStatus
  page: string
  created_at: string
  updated_at: string
  user_id: string
  author_name: string
  author_avatar: string | null
  comment_count: number
  last_reply_by_owner: boolean
}

export interface FeedbackComment {
  id: string
  body: string
  created_at: string
  user_id: string
  author_name: string
  author_avatar: string | null
  author_role: Role
}

export interface FeedbackDetail extends FeedbackItem {
  comments: FeedbackComment[]
}

/** Sends a file as multipart form data (for pictures). */
export async function uploadFile<T>(path: string, file: File): Promise<T> {
  const form = new FormData()
  form.append('file', file)
  const res = await fetch(`/api${path}`, { method: 'POST', body: form, credentials: 'same-origin' })
  const text = await res.text()
  const data = text ? JSON.parse(text) : undefined
  if (!res.ok) throw new ApiError(res.status, data?.error ?? res.statusText)
  return data as T
}
