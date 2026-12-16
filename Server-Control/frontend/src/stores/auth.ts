import { defineStore } from 'pinia'
import { api, type User } from '../api'

export const useAuth = defineStore('auth', {
  state: () => ({
    user: null as User | null,
    needsSetup: false,
    loaded: false,
    /** Address players connect to, set by the owner. Empty = this page's address. */
    gameHost: '',
    /** Outside address of this dashboard, for links people are sent. Empty = this page's address. */
    dashboardUrl: '',
  }),
  getters: {
    isOwner: (s) => s.user?.role === 'owner',
    canCreate: (s) => s.user?.role === 'owner' || s.user?.role === 'creator',
  },
  actions: {
    /** Called once on page load to find out who (if anyone) is signed in. */
    async load() {
      const status = await api.get<{ needs_setup: boolean }>('/status')
      this.needsSetup = status.needs_setup
      try {
        this.user = await api.get<User>('/me')
        await this.loadSite()
      } catch {
        this.user = null
      }
      this.loaded = true
    },
    async loadSite() {
      const site = await api.get<{ game_host: string; dashboard_url: string }>('/site')
      this.gameHost = site.game_host
      this.dashboardUrl = site.dashboard_url ?? ''
    },
    async login(username: string, password: string) {
      this.user = await api.post<User>('/login', { username, password })
      await this.loadSite()
    },
    async setup(username: string, password: string) {
      this.user = await api.post<User>('/setup', { username, password })
      await this.loadSite()
      this.needsSetup = false
    },
    async register(token: string, username: string, password: string) {
      this.user = await api.post<User>('/register', { token, username, password })
      await this.loadSite()
    },
    async logout() {
      await api.post('/logout')
      this.user = null
    },
  },
})
