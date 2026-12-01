import { create } from 'zustand'
import { persist } from 'zustand/middleware'
import type { Account, Transaction, RecurringRule, Loan, Asset, Invoice, UserTheme } from '../api'
import { getAccounts, getTransactions, getRecurringRules, getLoans, getAssets, getInvoices, getSettings, saveSettings, getThemes, setActiveTheme } from '../api'
import { applyUserTheme } from '../theme/apply'

interface NiervonState {
  accounts: Account[]
  transactions: Transaction[]
  recurringRules: RecurringRule[]
  loans: Loan[]
  assets: Asset[]
  invoices: Invoice[]
  selectedAccount: string | null
  currency: string
  theme: 'dark' | 'light'
  language: string
  sidebarOpen: boolean
  hydrated: boolean
  userThemes: UserTheme[]
  activeThemeId: string
  setAccounts: (accounts: Account[]) => void
  addAccount: (account: Account) => void
  updateAccount: (id: string, account: Partial<Account>) => void
  deleteAccount: (id: string) => void
  setTransactions: (transactions: Transaction[]) => void
  addTransaction: (transaction: Transaction) => void
  setRecurringRules: (rules: RecurringRule[]) => void
  addRecurringRule: (rule: RecurringRule) => void
  setLoans: (loans: Loan[]) => void
  addLoan: (loan: Loan) => void
  setAssets: (assets: Asset[]) => void
  addAsset: (asset: Asset) => void
  setInvoices: (invoices: Invoice[]) => void
  addInvoice: (invoice: Invoice) => void
  updateInvoice: (id: string, invoice: Partial<Invoice>) => void
  setSelectedAccount: (id: string | null) => void
  setCurrency: (currency: string) => void
  setLanguage: (language: string) => void
  setTheme: (theme: 'dark' | 'light') => void
  toggleSidebar: () => void
  setSidebarOpen: (open: boolean) => void
  setUserThemes: (themes: UserTheme[], activeId: string) => void
  /** Load backend state (disk-backed) into the store. Best-effort per area. */
  hydrateFromBackend: () => Promise<void>
}

export const useStore = create<NiervonState>()(
  persist(
    (set, get) => ({
      accounts: [],
      transactions: [],
      recurringRules: [],
      loans: [],
      assets: [],
      invoices: [],
      selectedAccount: null,
      currency: 'USD',
      theme: 'dark',
      language: 'en',
      sidebarOpen: true,
      hydrated: false,
      userThemes: [],
      activeThemeId: 'default-dark',
      setAccounts: (accounts) => set({ accounts }),
      addAccount: (account) => set((state) => ({ accounts: [...state.accounts, account] })),
      updateAccount: (id, account) =>
        set((state) => ({
          accounts: state.accounts.map((a) => (a.id === id ? { ...a, ...account } : a)),
        })),
      deleteAccount: (id) =>
        set((state) => ({
          accounts: state.accounts.filter((a) => a.id !== id),
        })),
      setTransactions: (transactions) => set({ transactions }),
      addTransaction: (transaction) =>
        set((state) => ({ transactions: [...state.transactions, transaction] })),
      setRecurringRules: (recurringRules) => set({ recurringRules }),
      addRecurringRule: (rule) =>
        set((state) => ({ recurringRules: [...state.recurringRules, rule] })),
      setLoans: (loans) => set({ loans }),
      addLoan: (loan) => set((state) => ({ loans: [...state.loans, loan] })),
      setAssets: (assets) => set({ assets }),
      addAsset: (asset) => set((state) => ({ assets: [...state.assets, asset] })),
      setInvoices: (invoices) => set({ invoices }),
      addInvoice: (invoice) =>
        set((state) => ({ invoices: [...state.invoices, invoice] })),
      updateInvoice: (id, invoice) =>
        set((state) => ({
          invoices: state.invoices.map((i) => (i.id === id ? { ...i, ...invoice } : i)),
        })),
      setSelectedAccount: (selectedAccount) => set({ selectedAccount }),
      setCurrency: (currency) => {
        set({ currency })
        // Remember choice in the backend too (survives reinstalls of UI state).
        saveSettings({ currency }).catch((e) => console.error('Failed to persist currency:', e))
      },
      setLanguage: (language) => {
        set({ language })
        saveSettings({ language }).catch((e) => console.error('Failed to persist language:', e))
      },
      setTheme: (theme) => {
        set({ theme })
        saveSettings({ theme }).catch((e) => console.error('Failed to persist theme:', e))
        // Keep the built-in UserTheme bases in sync so the studio and the
        // quick toggle never disagree about which base is active.
        const baseId = theme === 'light' ? 'default-light' : 'default-dark'
        setActiveTheme(baseId)
          .then(() => {
            const t = get().userThemes.find((x) => x.id === baseId)
            if (t) {
              applyUserTheme(t)
              set({ activeThemeId: baseId })
            }
          })
          .catch((e) => console.error('Failed to sync base theme:', e))
      },
      toggleSidebar: () => set((state) => ({ sidebarOpen: !state.sidebarOpen })),
      setSidebarOpen: (sidebarOpen) => set({ sidebarOpen }),
      setUserThemes: (userThemes, activeThemeId) => {
        set({ userThemes, activeThemeId })
        const active = userThemes.find((t) => t.id === activeThemeId)
        if (active) applyUserTheme(active)
      },
      hydrateFromBackend: async () => {
        if (get().hydrated) return
        try {
          const [settings, accounts, transactions, recurringRules, loans, assets, invoices, themes] = await Promise.all([
            getSettings().catch((e) => {
              console.error('Failed to load settings:', e)
              return null
            }),
            getAccounts().catch((e) => {
              console.error('Failed to load accounts:', e)
              return []
            }),
            getTransactions().catch((e) => {
              console.error('Failed to load transactions:', e)
              return []
            }),
            getRecurringRules().catch((e) => {
              console.error('Failed to load recurring rules:', e)
              return []
            }),
            getLoans().catch((e) => {
              console.error('Failed to load loans:', e)
              return []
            }),
            getAssets().catch((e) => {
              console.error('Failed to load assets:', e)
              return []
            }),
            getInvoices().catch((e) => {
              console.error('Failed to load invoices:', e)
              return []
            }),
            getThemes().catch((e) => {
              console.error('Failed to load themes:', e)
              return [] as UserTheme[]
            }),
          ])
          if (settings?.density?.density) {
            document.documentElement.dataset.density = settings.density.density
          }
          const activeId = settings?.active_theme_id ?? get().activeThemeId
          const active = themes.find((t) => t.id === activeId) ?? null
          if (active) applyUserTheme(active)
          set((state) => ({
            accounts,
            transactions,
            recurringRules,
            loans,
            assets,
            invoices,
            userThemes: themes.length > 0 ? themes : state.userThemes,
            activeThemeId: active ? active.id : state.activeThemeId,
            // Backend wins for shared prefs when it has them.
            currency: settings?.currency ?? state.currency,
            language: settings?.language ?? state.language,
            theme: active ? (active.is_dark ? 'dark' : 'light') : (settings?.theme === 'light' ? 'light' : settings?.theme === 'dark' ? 'dark' : state.theme),
            hydrated: true,
          }))
        } catch (error) {
          console.error('Backend hydration failed:', error)
          set({ hydrated: true })
        }
      },
    }),
    {
      name: 'niervon-storage',
      partialize: (state) => ({
        currency: state.currency,
        theme: state.theme,
        language: state.language,
        sidebarOpen: state.sidebarOpen,
        activeThemeId: state.activeThemeId,
      }),
    }
  )
)