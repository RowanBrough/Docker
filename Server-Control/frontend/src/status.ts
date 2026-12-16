import type { Server } from './api'
import { useAuth } from './stores/auth'

type TagType = 'success' | 'warning' | 'error' | 'default' | 'info'

/** Label and colour for a server's current state. */
export function statusTag(s: Server): { label: string; type: TagType } {
  if (s.state === 'installing') return { label: 'Installing', type: 'info' }
  if (s.state === 'error') return { label: 'Setup failed', type: 'error' }
  switch (s.status) {
    case 'running': return { label: 'Running', type: 'success' }
    case 'restarting': return { label: 'Restarting', type: 'warning' }
    case 'exited': case 'created': return { label: 'Stopped', type: 'default' }
    case 'missing': return { label: 'Container missing', type: 'error' }
    default: return { label: s.status, type: 'warning' }
  }
}

/** The domain or IP players use: the owner's setting, else this page's address. */
export function gameHost(): string {
  return useAuth().gameHost || location.hostname
}

/** A full link to a page of this dashboard, using its outside address when set. */
export function dashboardLink(path: string): string {
  return `${useAuth().dashboardUrl || location.origin}${path}`
}

/** True when the address shown would only work on the server itself. */
export function isLocalAddress(): boolean {
  return !useAuth().gameHost && ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)
}

/** "host:port" players type into the game. */
export function connectAddress(s: Server): string | null {
  const game = s.ports.find((p) => p.name === 'game') ?? s.ports[0]
  return game ? `${gameHost()}:${game.host}` : null
}
