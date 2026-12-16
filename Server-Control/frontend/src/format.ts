/** 1536 -> "1.5 KB". Uses 1024 steps like Windows does. */
export function formatBytes(n: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024
    i++
  }
  return `${n.toFixed(n < 10 && i > 0 ? 1 : 0)} ${units[i]}`
}

export function formatPercent(n: number): string {
  return `${n.toFixed(n < 10 ? 1 : 0)}%`
}

/** Green, then amber above 70%, red above 90%. */
export function usageStatus(percent: number): 'success' | 'warning' | 'error' {
  return percent > 90 ? 'error' : percent > 70 ? 'warning' : 'success'
}

/** "3 / 20 online", "3 online", or null when the game doesn't say. */
export function playersText(p: { online: number; max: number | null } | null | undefined): string | null {
  if (!p) return null
  return p.max ? `${p.online} / ${p.max} online` : `${p.online} online`
}
