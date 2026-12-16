import { ref } from 'vue'
import type { FeedbackKind, FeedbackStatus } from './api'

/** Opens the feedback box from anywhere. */
export const showFeedback = ref(false)
/** Goes up by one whenever something is sent, so open lists reload. */
export const feedbackSent = ref(0)

export const statusInfo: Record<FeedbackStatus, { label: string; type: 'default' | 'info' | 'warning' | 'success' | 'error' }> = {
  open: { label: 'Open', type: 'info' },
  planned: { label: 'Planned', type: 'warning' },
  in_progress: { label: 'In progress', type: 'warning' },
  done: { label: 'Done', type: 'success' },
  declined: { label: 'Declined', type: 'default' },
}

export const kindLabel: Record<FeedbackKind, string> = {
  game: 'Game request',
  bug: 'Bug',
  idea: 'Suggestion',
  other: 'Other',
}

/** "3 hours ago", "2 days ago". */
export function timeAgo(iso: string): string {
  const s = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000)
  const units: [number, string][] = [[86400 * 30, 'month'], [86400 * 7, 'week'], [86400, 'day'], [3600, 'hour'], [60, 'minute']]
  for (const [secs, name] of units) {
    const n = Math.floor(s / secs)
    if (n >= 1) return `${n} ${name}${n === 1 ? '' : 's'} ago`
  }
  return 'just now'
}
