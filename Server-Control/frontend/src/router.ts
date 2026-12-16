import { createRouter, createWebHistory } from 'vue-router'
import { useAuth } from './stores/auth'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', redirect: '/dashboard' },
    { path: '/dashboard', component: () => import('./views/DashboardView.vue') },
    { path: '/login', component: () => import('./views/LoginView.vue'), meta: { public: true } },
    { path: '/setup', component: () => import('./views/SetupView.vue'), meta: { public: true } },
    { path: '/invite/:token', component: () => import('./views/RegisterView.vue'), meta: { public: true } },
    { path: '/reset/:token', component: () => import('./views/ResetView.vue'), meta: { public: true } },
    { path: '/servers', component: () => import('./views/ServersView.vue') },
    { path: '/servers/new', component: () => import('./views/CreateServerView.vue') },
    { path: '/servers/:id/edit', component: () => import('./views/CreateServerView.vue') },
    { path: '/servers/:id', component: () => import('./views/ServerView.vue') },
    { path: '/users', component: () => import('./views/UsersView.vue') },
    { path: '/profile', component: () => import('./views/ProfileView.vue') },
    { path: '/feedback', component: () => import('./views/FeedbackView.vue') },
    { path: '/help', component: () => import('./views/HelpView.vue') },
    { path: '/activity', component: () => import('./views/ActivityView.vue') },
    { path: '/settings', component: () => import('./views/SettingsView.vue') },
  ],
})

// Send people to setup, or to sign in, before showing protected pages.
router.beforeEach(async (to) => {
  const auth = useAuth()
  if (!auth.loaded) await auth.load()
  if (auth.needsSetup && to.path !== '/setup') return '/setup'
  if (!to.meta.public && !auth.user) return { path: '/login', query: { next: to.fullPath } }
})
