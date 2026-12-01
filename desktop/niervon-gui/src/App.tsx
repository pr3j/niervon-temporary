import * as React from 'react'
import { BrowserRouter, Routes, Route } from 'react-router-dom'
import { TooltipProvider } from '@/components/ui/Tooltip'
import { useStore } from '@/store'
import { getLicenseStatus, getSettings, triggerAutoSave, type LicenseStatus } from '@/api'
import { dirFor } from '@/i18n/dict'
import { setFormatLocale } from '@/utils/helpers'
import { LicenseScreen } from '@/pages/License'
import { Layout } from '@/components/layout/Layout'
import { Dashboard } from '@/pages/Dashboard'
import { Accounts } from '@/pages/Accounts'
import { Transactions } from '@/pages/Transactions'
import { Recurring } from '@/pages/Recurring'
import { Forecast } from '@/pages/Forecast'
import { Scenarios } from '@/pages/Scenarios'
import { LoansAssets } from '@/pages/LoansAssets'
import { Invoices } from '@/pages/Invoices'
import { Bills } from '@/pages/Bills'
import { Payroll } from '@/pages/Payroll'
import { Budgets } from '@/pages/Budgets'
import { Reports } from '@/pages/Reports'
import { Help } from '@/pages/Help'
import { Settings as SettingsPage } from '@/pages/Settings'

function ThemeSync() {
  const theme = useStore((s) => s.theme)
  React.useEffect(() => {
    // `:root` holds the dark tokens, `.light` overrides them (see index.css).
    // Nothing applied the class before, so the light button appeared dead.
    document.documentElement.classList.toggle('light', theme === 'light')
    document.documentElement.style.colorScheme = theme
  }, [theme])
  return null
}

function I18nSync() {
  const language = useStore((s) => s.language)
  // Formatters read this before their first call in the same render pass.
  setFormatLocale(language)
  const dir = dirFor(language)
  React.useLayoutEffect(() => {
    document.documentElement.lang = language
    document.documentElement.dir = dir
  }, [language, dir])
  return null
}

/** Pull disk-backed backend state into the store once at startup. */
function Hydrate() {
  const hydrateFromBackend = useStore((s) => s.hydrateFromBackend)
  React.useEffect(() => {
    hydrateFromBackend()
  }, [hydrateFromBackend])
  return null
}

/**
 * Autosave: every `interval_minutes` (user setting) + one last save when the
 * page unloads, so a power outage loses at most the current keystroke.
 * Mutations also write through immediately on the backend.
 */
function AutosaveManager() {
  React.useEffect(() => {
    let timer: ReturnType<typeof setInterval> | undefined
    let cancelled = false

    const arm = async () => {
      try {
        const settings = await getSettings()
        if (cancelled || !settings.auto_save.enabled) return
        const minutes = Math.max(1, settings.auto_save.interval_minutes || 5)
        timer = setInterval(() => {
          triggerAutoSave().catch((e) => console.error('Auto-save failed:', e))
        }, minutes * 60 * 1000)
      } catch (error) {
        console.error('Failed to read auto-save settings:', error)
      }
    }
    arm()

    const onUnload = () => {
      triggerAutoSave().catch(() => {
        /* page is going away; nothing left to report to */
      })
    }
    window.addEventListener('beforeunload', onUnload)
    return () => {
      cancelled = true
      if (timer) clearInterval(timer)
      window.removeEventListener('beforeunload', onUnload)
    }
  }, [])
  return null
}

/** Nothing but the brand is visible while the stored license is checked. */
function BootScreen() {
  return (
    <div className="min-h-screen bg-background flex items-center justify-center">
      <img src="/logo.png" alt="Niervon" className="h-16 w-16 rounded-2xl object-contain opacity-80" />
    </div>
  )
}

/**
 * First run gate: the app stays locked until a signed license file is
 * installed. Later launches check the stored file offline before any data
 * or navigation is rendered.
 */
function LicenseGate({ children }: { children: React.ReactNode }) {
  const [status, setStatus] = React.useState<LicenseStatus | null>(null)

  React.useEffect(() => {
    let cancelled = false
    getLicenseStatus()
      .then((next) => {
        if (!cancelled) setStatus(next)
      })
      .catch((error) => {
        console.error('Failed to read license status:', error)
        if (!cancelled) setStatus({ licensed: false, reason: 'check_failed', license: null })
      })
    return () => {
      cancelled = true
    }
  }, [])

  if (status === null) return <BootScreen />
  if (!status.licensed) return <LicenseScreen initialStatus={status} onActivated={setStatus} />
  return <>{children}</>
}

function App() {
  return (
    <TooltipProvider>
      <ThemeSync />
      <I18nSync />
      <LicenseGate>
        <Hydrate />
        <AutosaveManager />
        <BrowserRouter>
          <Routes>
            <Route element={<Layout />}>
              <Route path="/" element={<Dashboard />} />
              <Route path="/accounts" element={<Accounts />} />
              <Route path="/transactions" element={<Transactions />} />
              <Route path="/recurring" element={<Recurring />} />
              <Route path="/forecast" element={<Forecast />} />
              <Route path="/scenarios" element={<Scenarios />} />
              <Route path="/loans-assets" element={<LoansAssets />} />
              <Route path="/invoices" element={<Invoices />} />
              <Route path="/bills" element={<Bills />} />
              <Route path="/payroll" element={<Payroll />} />
              <Route path="/budgets" element={<Budgets />} />
              <Route path="/reports" element={<Reports />} />
              <Route path="/help" element={<Help />} />
              <Route path="/settings" element={<SettingsPage />} />
            </Route>
          </Routes>
        </BrowserRouter>
      </LicenseGate>
    </TooltipProvider>
  )
}

export default App
