<script setup lang="ts">
import { computed, h, onMounted, onUnmounted, ref, watch, type Component } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  NConfigProvider, NMessageProvider, NDialogProvider, NDropdown, NIcon, darkTheme, type GlobalThemeOverrides,
} from 'naive-ui'
import {
  AddCircleOutline, ChatbubblesOutline, ChevronDown, GridOutline, LogOutOutline, MegaphoneOutline, PeopleOutline,
  PersonCircleOutline, ServerOutline, SettingsOutline, PulseOutline, HelpCircleOutline,
} from '@vicons/ionicons5'
import { api, type FeedbackItem } from './api'
import FeedbackModal from './components/FeedbackModal.vue'
import UserAvatar from './components/UserAvatar.vue'
import { feedbackSent, showFeedback } from './feedback'
import { useAuth } from './stores/auth'

const auth = useAuth()
const route = useRoute()
const router = useRouter()

// Dark colours, with the purple-to-pink of the logo as the accent.
const theme: GlobalThemeOverrides = {
  common: {
    primaryColor: '#a855f7',
    primaryColorHover: '#b872f9',
    primaryColorPressed: '#9333ea',
    primaryColorSuppl: '#a855f7',
    bodyColor: '#0d0e14',
    cardColor: '#161821',
    modalColor: '#161821',
    popoverColor: '#1c1f2a',
    tableColor: '#161821',
    inputColor: '#1c1f2a',
    borderColor: '#262a36',
    dividerColor: '#262a36',
    borderRadius: '8px',
  },
  Card: { borderColor: '#262a36' },
}

const showNav = computed(() => !!auth.user && !route.meta.public)

interface NavItem { to: string; label: string; icon: Component; show: boolean; badge?: number }
const nav = computed<NavItem[]>(() => [
  { to: '/dashboard', label: 'Dashboard', icon: GridOutline, show: true },
  { to: '/servers', label: 'Servers', icon: ServerOutline, show: true },
  { to: '/servers/new', label: 'New server', icon: AddCircleOutline, show: auth.canCreate },
  { to: '/users', label: auth.isOwner ? 'Users' : 'My people', icon: PeopleOutline, show: auth.canCreate },
  { to: '/activity', label: 'Activity', icon: PulseOutline, show: auth.isOwner },
  { to: '/feedback', label: auth.isOwner ? 'Feedback' : 'Requests', icon: ChatbubblesOutline, show: true, badge: newFeedback.value },
  { to: '/settings', label: 'Settings', icon: SettingsOutline, show: auth.isOwner },
  { to: '/help', label: 'Help', icon: HelpCircleOutline, show: true },
].filter((n) => n.show))

// The owner sees how many requests are still open; others see how many
// of theirs have a reply from the owner.
const newFeedback = ref(0)
async function countFeedback() {
  if (!auth.user) return
  try {
    const items = await api.get<FeedbackItem[]>('/feedback')
    newFeedback.value = auth.isOwner
      ? items.filter((i) => i.status === 'open').length
      : items.filter((i) => i.last_reply_by_owner && i.status !== 'done' && i.status !== 'declined').length
  } catch {
    newFeedback.value = 0
  }
}
let feedbackTimer: number | undefined
onMounted(() => {
  countFeedback()
  feedbackTimer = window.setInterval(countFeedback, 60000)
})
onUnmounted(() => window.clearInterval(feedbackTimer))
watch([feedbackSent, () => auth.user?.id, () => route.path], countFeedback)

/** The most specific menu item that matches the current page. */
const active = computed(() => {
  const matches = nav.value.filter((n) => route.path === n.to || route.path.startsWith(n.to + '/'))
  return matches.sort((a, b) => b.to.length - a.to.length)[0]?.to
})

const shownName = computed(() => auth.user?.display_name || auth.user?.username || '?')
const icon = (c: Component) => () => h(NIcon, null, { default: () => h(c) })
const userMenu = [
  { label: 'My profile', key: 'profile', icon: icon(PersonCircleOutline) },
  { label: 'My requests', key: 'feedback', icon: icon(ChatbubblesOutline) },
  { type: 'divider', key: 'd1' },
  { label: 'Sign out', key: 'logout', icon: icon(LogOutOutline) },
]

async function logout() {
  await auth.logout()
  router.push('/login')
}
function onUserMenu(key: string) {
  if (key === 'logout') logout()
  else router.push(`/${key}`)
}
</script>

<template>
  <n-config-provider :theme="darkTheme" :theme-overrides="theme">
    <n-message-provider>
      <n-dialog-provider>
        <div v-if="showNav" class="shell">
          <!-- Left menu on wide screens; a bar along the bottom on phones. -->
          <nav class="side">
            <router-link to="/dashboard" class="side-logo" aria-label="Server Control home">
              <img src="/logo-192.png" alt="" />
            </router-link>
            <router-link
              v-for="n in nav"
              :key="n.to"
              :to="n.to"
              class="side-item"
              :class="{ active: active === n.to }"
            >
              <n-icon :component="n.icon" class="side-icon" />
              <span>{{ n.label }}</span>
              <span v-if="n.badge" class="side-badge">{{ n.badge }}</span>
            </router-link>
            <button class="side-item side-logout" @click="logout">
              <n-icon :component="LogOutOutline" class="side-icon" />
              <span>Sign out</span>
            </button>
          </nav>

          <div class="main">
            <header class="top">
              <router-link to="/dashboard" class="top-brand">
                <img src="/logo-192.png" alt="" />
                <span>Server Control</span>
              </router-link>
              <n-dropdown trigger="click" :options="userMenu" @select="onUserMenu">
                <button class="top-user">
                  <UserAvatar :name="shownName" :src="auth.user?.avatar_url" :size="34" />
                  <span class="top-user-text">
                    <span class="role">{{ auth.user?.role }}</span>
                    <span class="name">{{ shownName }}</span>
                  </span>
                  <n-icon :component="ChevronDown" />
                </button>
              </n-dropdown>
            </header>
            <main class="content">
              <router-view />
            </main>
          </div>

          <!-- The suggestion box, reachable from every page. -->
          <button class="fab" title="Feedback and requests" @click="showFeedback = true">
            <n-icon :component="MegaphoneOutline" />
            <span>Feedback</span>
          </button>
          <FeedbackModal v-model:show="showFeedback" @sent="feedbackSent++" />
        </div>

        <!-- Sign-in, first-run setup and invite pages. -->
        <div v-else class="public">
          <div class="public-brand">
            <img src="/logo-192.png" alt="" />
            <span>Server Control</span>
          </div>
          <router-view />
        </div>
      </n-dialog-provider>
    </n-message-provider>
  </n-config-provider>
</template>

<style>
:root {
  --bg: #0d0e14;
  --surface: #161821;
  --surface-2: #1c1f2a;
  --border: #262a36;
  --muted: #8b90a0;
  --accent: #a855f7;
  --brand-gradient: linear-gradient(135deg, #5240de 0%, #a71eac 55%, #e0064a 100%);
}
body { font-family: system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif; background: var(--bg); color: #e6e6ef; }
a { text-decoration: none; color: inherit; }
.auth-card { max-width: 380px; margin: 0 auto; }
</style>

<style scoped>
.shell { display: flex; min-height: 100vh; background: var(--bg); }

/* ---------- left menu ---------- */
.side {
  position: fixed; inset: 0 auto 0 0; width: 96px; z-index: 20;
  display: flex; flex-direction: column; align-items: stretch; gap: 4px; padding: 14px 8px;
  background: var(--surface); border-right: 1px solid var(--border);
}
.side-logo { display: flex; justify-content: center; margin-bottom: 18px; }
.side-logo img { width: 48px; height: 48px; }
.side-item {
  position: relative; display: flex; flex-direction: column; align-items: center; gap: 6px;
  padding: 12px 4px; border-radius: 10px; color: var(--muted); font-size: 12px; text-align: center;
  background: none; border: 0; cursor: pointer; font-family: inherit; transition: color 0.15s, background 0.15s;
}
.side-item:hover { color: #e6e6ef; background: var(--surface-2); }
.side-item.active { color: #fff; background: rgba(168, 85, 247, 0.14); }
.side-item.active::before {
  content: ''; position: absolute; left: -8px; top: 10px; bottom: 10px; width: 3px; border-radius: 0 3px 3px 0;
  background: var(--brand-gradient);
}
.side-item.active .side-icon { color: var(--accent); }
.side-icon { font-size: 26px; }
.side-logout { margin-top: auto; }

/* ---------- top bar ---------- */
.main { flex: 1; min-width: 0; margin-left: 96px; display: flex; flex-direction: column; }
.top {
  height: 60px; display: flex; align-items: center; justify-content: flex-end; padding: 0 24px;
  border-bottom: 1px solid var(--border); background: rgba(13, 14, 20, 0.85); backdrop-filter: blur(8px);
  position: sticky; top: 0; z-index: 10;
}
.top-brand { display: none; align-items: center; gap: 10px; font-weight: 700; margin-right: auto; }
.top-brand img { width: 32px; height: 32px; }
.top-user {
  display: flex; align-items: center; gap: 10px; background: none; border: 0; color: inherit; cursor: pointer;
  padding: 6px 8px; border-radius: 10px; font-family: inherit;
}
.top-user:hover { background: var(--surface-2); }

.side-badge {
  position: absolute; top: 6px; right: 14px; min-width: 18px; height: 18px; padding: 0 5px; box-sizing: border-box;
  border-radius: 999px; background: #e0064a; color: #fff; font-size: 11px; font-weight: 700; line-height: 18px;
}

/* ---------- feedback button ---------- */
.fab {
  position: fixed; right: 22px; bottom: 22px; z-index: 30; display: flex; align-items: center; gap: 8px;
  padding: 11px 18px; border: 0; border-radius: 999px; cursor: pointer; font: inherit; font-weight: 600; color: #fff;
  background: var(--brand-gradient); box-shadow: 0 8px 24px rgba(167, 30, 172, 0.4); transition: transform 0.15s;
}
.fab:hover { transform: translateY(-2px); }
.fab .n-icon { font-size: 18px; }
.top-user-text { display: flex; flex-direction: column; align-items: flex-start; line-height: 1.2; }
.top-user-text .role { font-size: 11px; color: var(--muted); text-transform: capitalize; }
.top-user-text .name { font-size: 14px; font-weight: 600; }
.content { padding: 28px 32px 40px; max-width: 1280px; width: 100%; box-sizing: border-box; margin: 0 auto; }

/* ---------- sign-in pages ---------- */
.public { min-height: 100vh; padding: 8vh 16px 32px; box-sizing: border-box; background: radial-gradient(ellipse at top, #1d1430 0%, var(--bg) 60%); }
.public-brand { display: flex; flex-direction: column; align-items: center; gap: 10px; margin-bottom: 24px; font-weight: 700; font-size: 20px; }
.public-brand img { width: 88px; height: 88px; }

/* ---------- phones and small tablets ---------- */
@media (max-width: 760px) {
  .side {
    inset: auto 0 0 0; width: auto; height: 64px; flex-direction: row; justify-content: space-around;
    padding: 4px 6px calc(4px + env(safe-area-inset-bottom)); border-right: 0; border-top: 1px solid var(--border); gap: 0;
  }
  .side-logo, .side-logout { display: none; }
  .side-item { flex: 1; padding: 6px 2px; gap: 3px; font-size: 10px; }
  .side-item.active::before { left: 20%; right: 20%; top: -4px; bottom: auto; width: auto; height: 3px; border-radius: 0 0 3px 3px; }
  .side-icon { font-size: 22px; }
  .main { margin-left: 0; padding-bottom: 72px; }
  .top { padding: 0 14px; }
  .top-brand { display: flex; }
  .top-user-text { display: none; }
  .content { padding: 18px 14px 24px; }
  .side-badge { right: calc(50% - 22px); top: 2px; }
  .fab { bottom: 78px; right: 14px; padding: 12px; }
  .fab span { display: none; }
}
</style>
