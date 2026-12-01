'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Select } from '@/components/ui/Select'
import { Switch } from '@/components/ui/Switch'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { Separator } from '@/components/ui/Separator'
import { Sun, Moon, Database, Save, Download, Upload, RefreshCw, Settings as SettingsIcon, Palette, Shield, Bell, Trash2, SwatchBook, Plus, Check } from 'lucide-react'
import { AboutCard } from '@/components/AboutCard'
import { useStore } from '@/store'
import {
  persistToSqlite, loadFromSqlite, exportData, importData,
  getSettings, saveSettings, setTraySettings, setDensity, setActiveGoal,
  createBackup, restoreBackup, AppSettings,
  getSavingsGoals, createSavingsGoal, deleteSavingsGoal, SavingsGoal,
  getThemes, createTheme, updateTheme, deleteTheme, setActiveTheme,
  exportTheme, importTheme, UserTheme,
} from '@/api'
import { THEME_COLOR_FIELDS, applyUserTheme, themeVars, cssToHex, hexToHslCss, newCustomTheme, type ThemeColorField } from '@/theme/apply'
import { currencyOptions } from '@/utils/currencies'
import { formatMoney } from '@/utils/helpers'
import { t, tf } from '@/i18n/dict'

const DEFAULT_SETTINGS: AppSettings = {
  theme: 'dark',
  currency: 'USD',
  language: 'en',
  date_format: 'MM/DD/YYYY',
  number_format: 'US',
  density: { density: 'comfortable' },
  notifications: {
    enabled: true,
    low_balance_threshold: 100,
    upcoming_bills_days: 7,
    budget_warnings: true,
    anomaly_detection: true,
    goal_suggestions: true,
    auto_save_notifications: true,
  },
  tray: { close_to_tray: true, start_minimized: false, run_at_startup: false, run_at_startup_in_tray: false },
  auto_save: { enabled: true, interval_minutes: 5, last_save: null },
  backup: { auto_backup_enabled: true, backup_interval_hours: 24, max_backups: 10, backup_path: null, last_backup: null },
  goals: { active_goal_id: null, suggestion_frequency_hours: 24 },
  themes: [],
  active_theme_id: '',
}

export function Settings() {
  const { theme, setTheme, currency, setCurrency, language, setLanguage } = useStore()
  const [settings, setSettings] = React.useState<AppSettings>(DEFAULT_SETTINGS)
  const [loaded, setLoaded] = React.useState(false)
  const [persisting, setPersisting] = React.useState(false)
  const [importing, setImporting] = React.useState(false)
  const [importText, setImportText] = React.useState('')
  const [goalInput, setGoalInput] = React.useState('')
  const [notice, setNotice] = React.useState<string | null>(null)

  React.useEffect(() => {
    getSettings()
      .then((s) => {
        setSettings(s)
        setGoalInput(s.goals.active_goal_id ?? '')
        applyDensity(s.density.density)
      })
      .catch((e) => console.error('Failed to load settings:', e))
      .finally(() => setLoaded(true))
  }, [])

  const flash = (msg: string) => {
    setNotice(msg)
    window.setTimeout(() => setNotice(null), 4000)
  }

  const update = async (patch: Parameters<typeof saveSettings>[0], next: AppSettings) => {
    setSettings(next)
    try {
      await saveSettings(patch)
    } catch (error) {
      console.error('Failed to save settings:', error)
      flash(t(language, 'set.saveError'))
    }
  }

  const applyDensity = (d: string) => {
    document.documentElement.dataset.density = d
  }

  const handleDensity = async (d: string) => {
    const next = { ...settings, density: { density: d } }
    setSettings(next)
    applyDensity(d)
    try {
      await setDensity({ density: d })
    } catch (error) {
      console.error('Failed to save density:', error)
    }
  }

  const handleTray = async (key: keyof AppSettings['tray']) => {
    const tray = { ...settings.tray, [key]: !settings.tray[key] }
    // Keep the autostart flags consistent: "in tray" implies startup, and
    // switching startup off clears "in tray". A lone in_tray flag would
    // otherwise register an entry that never launches.
    if (key === 'run_at_startup_in_tray' && tray.run_at_startup_in_tray) tray.run_at_startup = true
    if (key === 'run_at_startup' && !tray.run_at_startup) tray.run_at_startup_in_tray = false
    const next = { ...settings, tray }
    setSettings(next)
    try {
      await setTraySettings(next.tray)
    } catch (error) {
      console.error('Failed to save tray settings:', error)
    }
  }

  const handleNotif = async (key: keyof AppSettings['notifications']) => {
    const current = settings.notifications[key]
    const next = {
      ...settings,
      notifications: { ...settings.notifications, [key]: typeof current === 'boolean' ? !current : current },
    }
    setSettings(next)
    await update({ notifications: next.notifications }, next)
  }

  const handlePersist = async () => {
    setPersisting(true)
    try {
      await persistToSqlite()
      flash(t(language, 'set.savedToDisk'))
    } catch (error) {
      console.error('Persist failed:', error)
      flash(t(language, 'set.persistError'))
    } finally {
      setPersisting(false)
    }
  }

  const handleLoad = async () => {
    setPersisting(true)
    try {
      await loadFromSqlite()
      flash(t(language, 'set.reloadedFromDisk'))
    } catch (error) {
      console.error('Load failed:', error)
      flash(t(language, 'set.loadError'))
    } finally {
      setPersisting(false)
    }
  }

  const handleExport = async () => {
    try {
      const data = await exportData()
      const blob = new Blob([data], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `niervon-backup-${new Date().toISOString().split('T')[0]}.json`
      a.click()
      URL.revokeObjectURL(url)
    } catch (error) {
      console.error('Export failed:', error)
      flash(t(language, 'set.exportError'))
    }
  }

  const handleBackupDownload = async () => {
    try {
      const data = await createBackup()
      const blob = new Blob([data], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `niervon-full-backup-${new Date().toISOString().split('T')[0]}.json`
      a.click()
      URL.revokeObjectURL(url)
    } catch (error) {
      console.error('Backup failed:', error)
      flash(t(language, 'set.backupError'))
    }
  }

  const handleImport = async () => {
    if (!importText.trim()) return
    setImporting(true)
    try {
      await importData(importText)
      flash(t(language, 'set.importedOk'))
      setImportText('')
    } catch (error) {
      console.error('Import failed:', error)
      flash(t(language, 'set.importError'))
    } finally {
      setImporting(false)
    }
  }

  const handleRestore = async () => {
    if (!importText.trim()) return
    setImporting(true)
    try {
      await restoreBackup(importText)
      flash(t(language, 'set.restoredOk'))
      setImportText('')
      const s = await getSettings()
      setSettings(s)
    } catch (error) {
      console.error('Restore failed:', error)
      flash(t(language, 'set.restoreError'))
    } finally {
      setImporting(false)
    }
  }

  const handleGoal = async () => {
    const id = goalInput.trim()
    if (!id) return
    const next = { ...settings, goals: { ...settings.goals, active_goal_id: id } }
    setSettings(next)
    try {
      await setActiveGoal(id)
      flash(tf(language, 'set.goalSet', { id }))
    } catch (error) {
      console.error('Failed to set goal:', error)
    }
  }

  if (!loaded) {
    return <div className="text-muted-foreground">{t(language, 'set.loading')}</div>
  }

  return (
    <div className="space-y-6 animate-in max-w-4xl">
      <div>
        <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.settingsT')}</h1>
        <p className="text-muted-foreground mt-1">{t(language, 'page.settingsS')}</p>
        {notice && (
          <div className="mt-3 p-3 rounded-lg bg-primary/10 border border-primary/20 text-sm">{notice}</div>
        )}
      </div>

      <Tabs defaultValue="general">
        <TabList>
          <TabTrigger value="general">
            <SettingsIcon className="h-4 w-4 me-2" />
            {t(language, 'set.general')}
          </TabTrigger>
          <TabTrigger value="appearance">
            <Palette className="h-4 w-4 me-2" />
            {t(language, 'set.appearance')}
          </TabTrigger>
          <TabTrigger value="themes">
            <SwatchBook className="h-4 w-4 me-2" />
            {t(language, 'set.themes')}
          </TabTrigger>
          <TabTrigger value="data">
            <Database className="h-4 w-4 me-2" />
            {t(language, 'set.data')}
          </TabTrigger>
          <TabTrigger value="advanced">
            <Shield className="h-4 w-4 me-2" />
            {t(language, 'set.advanced')}
          </TabTrigger>
        </TabList>

        <TabContent value="general" className="space-y-6">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.genPrefs')}</CardTitle>
              <CardDescription>{t(language, 'set.basicSettings')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.currency')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.currencyDesc')}</p>
                </div>
                <Select
                  value={currency}
                  onChange={(e) => setCurrency(e.target.value)}
                  options={currencyOptions(language)}
                  className="w-48"
                />
              </div>
              <Separator />
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.language')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.languageDesc')}</p>
                </div>
                <Select
                  value={language}
                  onChange={(e) => {
                    setLanguage(e.target.value)
                    const next = { ...settings, language: e.target.value }
                    setSettings(next)
                  }}
                  options={[
                    { value: 'en', label: 'English' },
                    { value: 'de', label: 'Deutsch' },
                    { value: 'fa', label: 'فارسی' },
                  ]}
                  className="w-48"
                />
              </div>
              <Separator />
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.dateFormat')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.dateDesc')}</p>
                </div>
                <Select
                  value={settings.date_format}
                  onChange={(e) => {
                    const next = { ...settings, date_format: e.target.value }
                    setSettings(next)
                    update({ date_format: e.target.value }, next)
                  }}
                  options={[
                    { value: 'MM/DD/YYYY', label: 'MM/DD/YYYY (US)' },
                    { value: 'DD/MM/YYYY', label: 'DD/MM/YYYY (EU)' },
                    { value: 'YYYY-MM-DD', label: 'YYYY-MM-DD (ISO)' },
                  ]}
                  className="w-48"
                />
              </div>
              <Separator />
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.numberFormat')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.numberDesc')}</p>
                </div>
                <Select
                  value={settings.number_format}
                  onChange={(e) => {
                    const next = { ...settings, number_format: e.target.value }
                    setSettings(next)
                    update({ number_format: e.target.value }, next)
                  }}
                  options={[
                    { value: 'US', label: '1,234.56 (US)' },
                    { value: 'EU', label: '1.234,56 (EU)' },
                    { value: 'SPACE', label: '1 234,56' },
                  ]}
                  className="w-48"
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.autosave')}</CardTitle>
              <CardDescription>{t(language, 'set.autosaveDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.autosaveOn')}</p>
                  <p className="text-sm text-muted-foreground">
                    {settings.auto_save.last_save ? `${t(language, 'set.lastSaved')}: ${settings.auto_save.last_save}` : t(language, 'set.neverSaved')}
                  </p>
                </div>
                <Switch
                  checked={settings.auto_save.enabled}
                  onChange={() => {
                    const next = { ...settings, auto_save: { ...settings.auto_save, enabled: !settings.auto_save.enabled } }
                    setSettings(next)
                    update({ auto_save: next.auto_save }, next)
                  }}
                />
              </div>
              <Separator />
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.autosaveEvery')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.autosaveEveryDesc')}</p>
                </div>
                <input
                  type="number"
                  min={1}
                  max={120}
                  value={settings.auto_save.interval_minutes}
                  onChange={(e) => {
                    const v = Math.max(1, parseInt(e.target.value || '5', 10))
                    const next = { ...settings, auto_save: { ...settings.auto_save, interval_minutes: v } }
                    setSettings(next)
                    update({ auto_save: next.auto_save }, next)
                  }}
                  className="w-24 rounded-lg border border-input bg-background px-3 py-2 text-sm"
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><Bell className="h-4 w-4" /> {t(language, 'set.tray')}</CardTitle>
              <CardDescription>{t(language, 'set.trayDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              {(
                [
                  ['close_to_tray', 'set.closeToTray', 'set.closeToTrayDesc'],
                  ['start_minimized', 'set.startMinimized', 'set.startMinimizedDesc'],
                  ['run_at_startup', 'set.runAtStartup', 'set.runAtStartupDesc'],
                  ['run_at_startup_in_tray', 'set.startupInTray', 'set.startupInTrayDesc'],
                ] as const
              ).map(([key, labelKey, descKey]) => (
                <div key={key}>
                  <div className="flex items-center justify-between">
                    <div>
                      <p className="font-medium">{t(language, labelKey)}</p>
                      <p className="text-sm text-muted-foreground">{t(language, descKey)}</p>
                    </div>
                    <div className={key === 'run_at_startup_in_tray' && !settings.tray.run_at_startup ? 'opacity-50' : undefined}>
                      <Switch
                        checked={settings.tray[key]}
                        disabled={key === 'run_at_startup_in_tray' && !settings.tray.run_at_startup}
                        onChange={() => handleTray(key)}
                      />
                    </div>
                  </div>
                  <Separator className="mt-4" />
                </div>
              ))}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.finGoals')}</CardTitle>
              <CardDescription>{t(language, 'set.goalsDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <GoalsManager
                activeGoalId={settings.goals.active_goal_id ?? null}
                currency={currency}
                onActiveChange={(id) => {
                  const next = { ...settings, goals: { ...settings.goals, active_goal_id: id } }
                  setSettings(next)
                  setGoalInput(id ?? '')
                }}
                flash={flash}
              />
              <Separator />
              <div className="flex gap-2">
                <input
                  value={goalInput}
                  onChange={(e) => setGoalInput(e.target.value)}
                  placeholder={t(language, 'set.goalIdPh')}
                  className="flex-1 rounded-lg border border-input bg-background px-3 py-2 text-sm"
                />
                <Button onClick={handleGoal}>{t(language, 'set.setActive')}</Button>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.notifs')}</CardTitle>
              <CardDescription>{t(language, 'set.notifsDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <p className="font-medium">{t(language, 'set.enableNotifs')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.enableNotifsDesc')}</p>
                </div>
                <Switch checked={settings.notifications.enabled} onChange={() => handleNotif('enabled')} />
              </div>
              <Separator />
              {(
                [
                  ['budget_warnings', 'set.budgetWarnings', 'set.budgetWarningsDesc'],
                  ['anomaly_detection', 'set.anomaly', 'set.anomalyDesc'],
                  ['goal_suggestions', 'set.goalSugg', 'set.goalSuggDesc'],
                  ['auto_save_notifications', 'set.autosaveNotices', 'set.autosaveNoticesDesc'],
                ] as const
              ).map(([key, labelKey, descKey]) => (
                <div key={key}>
                  <div className="flex items-center justify-between">
                    <div>
                      <p className="font-medium">{t(language, labelKey)}</p>
                      <p className="text-sm text-muted-foreground">{t(language, descKey)}</p>
                    </div>
                    <Switch checked={settings.notifications[key]} onChange={() => handleNotif(key)} />
                  </div>
                  <Separator className="mt-4" />
                </div>
              ))}
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="appearance" className="space-y-6">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.theme')}</CardTitle>
              <CardDescription>{t(language, 'set.themeDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="grid grid-cols-2 gap-4">
                <Button
                  variant={theme === 'dark' ? 'default' : 'outline'}
                  className="h-24 flex flex-col items-center justify-center gap-3"
                  onClick={() => setTheme('dark')}
                >
                  <Moon className="h-8 w-8" />
                  <span>{t(language, 'set.dark')}</span>
                </Button>
                <Button
                  variant={theme === 'light' ? 'default' : 'outline'}
                  className="h-24 flex flex-col items-center justify-center gap-3"
                  onClick={() => setTheme('light')}
                >
                  <Sun className="h-8 w-8" />
                  <span>{t(language, 'set.light')}</span>
                </Button>
              </div>
              <p className="text-xs text-muted-foreground">{t(language, 'set.themesNote')}</p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.density')}</CardTitle>
              <CardDescription>{t(language, 'set.densityDesc')}</CardDescription>
            </CardHeader>
            <CardContent>
              <div className="flex gap-4">
                {(['compact', 'comfortable', 'spacious'] as const).map((d) => (
                  <Button
                    key={d}
                    variant={settings.density.density === d ? 'default' : 'outline'}
                    className="flex-1 capitalize"
                    onClick={() => handleDensity(d)}
                  >
                    {d === 'compact' ? t(language, 'set.compact') : d === 'comfortable' ? t(language, 'set.comfortable') : t(language, 'set.spacious')}
                  </Button>
                ))}
              </div>
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="themes" className="space-y-6">
          <ThemeStudio flash={flash} />
        </TabContent>

        <TabContent value="data" className="space-y-6">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.database')}</CardTitle>
              <CardDescription>{t(language, 'set.databaseDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <Button variant="outline" onClick={handlePersist} disabled={persisting} className="h-20 flex flex-col gap-2 justify-center">
                  <Save className="h-6 w-6 mx-auto" />
                  <span>{t(language, 'set.saveNow')}</span>
                  <span className="text-xs text-muted-foreground">{t(language, 'set.saveNowDesc')}</span>
                </Button>
                <Button variant="outline" onClick={handleLoad} disabled={persisting} className="h-20 flex flex-col gap-2 justify-center">
                  <RefreshCw className="h-6 w-6 mx-auto" />
                  <span>{t(language, 'set.reloadDisk')}</span>
                  <span className="text-xs text-muted-foreground">{t(language, 'set.reloadDesc')}</span>
                </Button>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'set.backupRestore')}</CardTitle>
              <CardDescription>{t(language, 'set.backupRestoreDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <Button variant="outline" onClick={handleExport} className="h-20 flex flex-col gap-2 justify-center">
                  <Download className="h-6 w-6 mx-auto" />
                  <span>{t(language, 'set.exportData')}</span>
                  <span className="text-xs text-muted-foreground">{t(language, 'set.exportDataDesc')}</span>
                </Button>
                <Button variant="outline" onClick={handleBackupDownload} className="h-20 flex flex-col gap-2 justify-center">
                  <Download className="h-6 w-6 mx-auto" />
                  <span>{t(language, 'set.fullBackup')}</span>
                  <span className="text-xs text-muted-foreground">{t(language, 'set.fullBackupDesc')}</span>
                </Button>
              </div>
              <div className="space-y-2">
                <textarea
                  placeholder={t(language, 'set.importPh')}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                  className="min-h-[80px] w-full rounded-lg border border-input bg-background px-3 py-2 text-sm placeholder:text-muted-foreground focus-ring"
                />
                <div className="grid grid-cols-2 gap-2">
                  <Button variant="outline" onClick={handleImport} disabled={importing} className="w-full">
                    <Upload className="h-4 w-4 me-2" />
                    {t(language, 'set.importData')}
                  </Button>
                  <Button variant="outline" onClick={handleRestore} disabled={importing} className="w-full">
                    <Upload className="h-4 w-4 me-2" />
                    {t(language, 'set.restoreBackup')}
                  </Button>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card className="border-rose-500/50">
            <CardHeader>
              <CardTitle className="text-rose-500">{t(language, 'set.danger')}</CardTitle>
              <CardDescription>{t(language, 'set.dangerDesc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex items-center justify-between p-4 rounded-lg bg-rose-500/10 border border-rose-500/20">
                <div>
                  <p className="font-medium text-rose-500">{t(language, 'set.resetAll')}</p>
                  <p className="text-sm text-muted-foreground">{t(language, 'set.resetAllDesc')}</p>
                </div>
                <Button variant="destructive" size="sm" onClick={() => flash(t(language, 'set.resetDisabled'))}>
                  <Trash2 className="h-4 w-4 me-2" />
                  {t(language, 'set.reset')}
                </Button>
              </div>
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="advanced" className="space-y-6">
          <AboutCard />
        </TabContent>
      </Tabs>
    </div>
  )
}

function GoalsManager({
  activeGoalId, currency, onActiveChange, flash,
}: {
  activeGoalId: string | null
  currency: string
  onActiveChange: (id: string | null) => void
  flash: (msg: string) => void
}) {
  const [goals, setGoals] = React.useState<SavingsGoal[]>([])
  const [name, setName] = React.useState('')
  const [target, setTarget] = React.useState('')
  const { language } = useStore()

  React.useEffect(() => {
    getSavingsGoals()
      .then(setGoals)
      .catch((e) => console.error('Failed to load savings goals:', e))
  }, [])

  const handleCreate = async () => {
    if (!name.trim() || !target) return
    try {
      const goal = await createSavingsGoal({
        id: crypto.randomUUID(),
        name: name.trim(),
        target_minor_units: Math.round(parseFloat(target) * 100),
        currency,
      })
      setGoals([...goals, goal])
      setName('')
      setTarget('')
    } catch (error) {
      console.error('Failed to create goal:', error)
      flash(t(language, 'set.goalCreateError'))
    }
  }

  const handleDelete = async (id: string) => {
    if (!confirm(t(language, 'set.goalDeleteConfirm'))) return
    try {
      await deleteSavingsGoal(id)
      setGoals(goals.filter((g) => g.id !== id))
      if (activeGoalId === id) onActiveChange(null)
    } catch (error) {
      console.error('Failed to delete goal:', error)
    }
  }

  const handleActivate = async (id: string) => {
    try {
      await setActiveGoal(id)
      onActiveChange(id)
      flash(t(language, 'set.goalActivated'))
    } catch (error) {
      console.error('Failed to set active goal:', error)
    }
  }

  if (goals.length === 0) {
    return (
      <div>
        <p className="text-sm text-muted-foreground mb-3">{t(language, 'set.goalsEmpty')}</p>
        <div className="flex gap-2">
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t(language, 'set.goalNamePh')}
            className="flex-1 rounded-lg border border-input bg-background px-3 py-2 text-sm"
          />
          <input
            value={target}
            onChange={(e) => setTarget(e.target.value)}
            placeholder={t(language, 'set.target')}
            type="number"
            min="0"
            step="0.01"
            className="w-32 rounded-lg border border-input bg-background px-3 py-2 text-sm"
          />
          <Button onClick={handleCreate}>{t(language, 'common.create')}</Button>
        </div>
      </div>
    )
  }

  return (
    <div className="space-y-2">
      {goals.map((g) => {
        const pct = g.target.minor_units > 0 ? Math.min(100, Math.round((g.current.minor_units / g.target.minor_units) * 100)) : 0
        const active = activeGoalId === g.id
        return (
          <div key={g.id} className={`p-3 rounded-lg border ${active ? 'border-primary/40 bg-primary/5' : 'border-border/50'}`}>
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0">
                <p className="font-medium truncate">{g.name}</p>
                <p className="text-xs text-muted-foreground">
                  {tf(language, 'set.goalOf', { current: formatMoney(g.current.minor_units, g.target.currency), target: formatMoney(g.target.minor_units, g.target.currency) })} · {pct}%
                </p>
              </div>
              <div className="flex gap-1 shrink-0">
                {!active && (
                  <Button size="sm" variant="outline" onClick={() => handleActivate(g.id)}>{t(language, 'set.setActive')}</Button>
                )}
                <Button size="sm" variant="ghost" onClick={() => handleDelete(g.id)}>{t(language, 'common.delete')}</Button>
              </div>
            </div>
            <div className="h-1.5 bg-muted rounded-full overflow-hidden mt-2">
              <div className="h-full bg-primary rounded-full" style={{ width: `${pct}%` }} />
            </div>
          </div>
        )
      })}
      <div className="flex gap-2 pt-1">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t(language, 'set.newGoalName')}
          className="flex-1 rounded-lg border border-input bg-background px-3 py-2 text-sm"
        />
        <input
          value={target}
          onChange={(e) => setTarget(e.target.value)}
          placeholder={t(language, 'set.target')}
          type="number"
          min="0"
          step="0.01"
          className="w-32 rounded-lg border border-input bg-background px-3 py-2 text-sm"
        />
        <Button onClick={handleCreate}>{t(language, 'common.create')}</Button>
      </div>
    </div>
  )
}

/**
 * Theme studio: create, edit (with live preview), apply, export and import
 * `.nrvtheme` files (which are UserTheme JSON). Everything persists to the
 * backend settings file, so choices survive restarts.
 */
function ThemeStudio({ flash }: { flash: (msg: string) => void }) {
  const { userThemes, activeThemeId, setUserThemes, setTheme, language } = useStore()
  const [themes, setThemes] = React.useState<UserTheme[]>(userThemes)
  const [activeId, setActiveId] = React.useState(activeThemeId)
  const [editingId, setEditingId] = React.useState<string | null>(null)
  const [draft, setDraft] = React.useState<UserTheme | null>(null)
  const [dirty, setDirty] = React.useState(false)
  const fileRef = React.useRef<HTMLInputElement>(null)

  React.useEffect(() => {
    getThemes()
      .then((list) => {
        setThemes(list)
        const active = list.find((x) => x.id === useStore.getState().activeThemeId) ?? list[0]
        if (active) {
          setActiveId(active.id)
          setUserThemes(list, active.id)
        }
      })
      .catch((e) => console.error('Failed to load themes:', e))
  }, [setUserThemes])

  const syncStore = (list: UserTheme[], active: string) => {
    setThemes(list)
    setActiveId(active)
    setUserThemes(list, active)
  }

  const startEdit = (theme: UserTheme) => {
    setEditingId(theme.id)
    setDraft({ ...theme, colors: { ...theme.colors } })
    setDirty(false)
  }

  const setColor = (field: ThemeColorField, hex: string) => {
    if (!draft) return
    setDraft({ ...draft, colors: { ...draft.colors, [field]: hexToHslCss(hex) } })
    setDirty(true)
  }

  const handleSave = async () => {
    if (!draft) return
    try {
      const saved = await updateTheme({ ...draft, updated_at: new Date().toISOString() })
      const list = themes.map((theme) => (theme.id === saved.id ? saved : theme))
      syncStore(list, activeId)
      if (saved.id === activeId) applyUserTheme(saved)
      setDraft(saved)
      setDirty(false)
      flash(tf(language, 'set.themeSaved', { name: saved.name }))
    } catch (error) {
      console.error('Failed to save theme:', error)
      flash(t(language, 'set.themeSaveError'))
    }
  }

  const handleApply = async (theme: UserTheme) => {
    try {
      await setActiveTheme(theme.id)
      syncStore(themes, theme.id)
      applyUserTheme(theme)
      setTheme(theme.is_dark ? 'dark' : 'light')
      flash(tf(language, 'set.themeApplied', { name: theme.name }))
    } catch (error) {
      console.error('Failed to apply theme:', error)
      flash(t(language, 'set.themeApplyError'))
    }
  }

  const handleDelete = async (id: string) => {
    if (themes.length <= 1) {
      flash(t(language, 'set.lastTheme'))
      return
    }
    if (!confirm(t(language, 'set.themeDeleteConfirm'))) return
    try {
      await deleteTheme(id)
      const list = themes.filter((theme) => theme.id !== id)
      const nextActive = id === activeId ? list[0].id : activeId
      if (id === activeId) {
        await setActiveTheme(nextActive)
        applyUserTheme(list[0])
      }
      syncStore(list, nextActive)
      if (editingId === id) {
        setEditingId(null)
        setDraft(null)
      }
    } catch (error) {
      console.error('Failed to delete theme:', error)
      flash(t(language, 'set.themeDeleteError'))
    }
  }

  const handleDuplicate = async (theme: UserTheme) => {
    try {
      const copy = newCustomTheme(theme, `${theme.name} copy`)
      const created = await createTheme(copy)
      const list = [...themes, created]
      syncStore(list, activeId)
      startEdit(created)
    } catch (error) {
      console.error('Failed to duplicate theme:', error)
      flash(t(language, 'set.themeDuplicateError'))
    }
  }

  const handleExport = async (theme: UserTheme) => {
    try {
      const json = await exportTheme(theme.id)
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `${theme.name.replace(/[^a-z0-9-_]+/gi, '-').toLowerCase() || 'theme'}.nrvtheme`
      a.click()
      URL.revokeObjectURL(url)
    } catch (error) {
      console.error('Failed to export theme:', error)
      flash(t(language, 'set.themeExportError'))
    }
  }

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (!file) return
    try {
      const text = await file.text()
      const imported = await importTheme(text)
      const list = [...themes, imported]
      syncStore(list, activeId)
      startEdit(imported)
      flash(tf(language, 'set.themeImported', { name: imported.name }))
    } catch (error) {
      console.error('Failed to import theme:', error)
      flash(t(language, 'set.themeImportError'))
    } finally {
      if (fileRef.current) fileRef.current.value = ''
    }
  }

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t(language, 'set.yourThemes')}</CardTitle>
          <CardDescription>{t(language, 'set.yourThemesDesc')}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-2">
          {themes.map((theme) => (
            <div key={theme.id} className={`flex items-center gap-3 p-3 rounded-lg border ${theme.id === activeId ? 'border-primary/40 bg-primary/5' : 'border-border/50'}`}>
              <div className="flex -space-x-1 rtl:space-x-reverse">
                {(['primary', 'accent', 'background', 'destructive'] as const).map((k) => (
                  <span
                    key={k}
                    className="w-6 h-6 rounded-full border border-border"
                    style={{ backgroundColor: theme.colors[k] }}
                    title={k}
                  />
                ))}
              </div>
              <div className="flex-1 min-w-0">
                <p className="font-medium truncate">{theme.name}</p>
                <p className="text-xs text-muted-foreground">
                  {theme.is_dark ? t(language, 'set.darkBase') : t(language, 'set.lightBase')}
                  {theme.id === activeId ? ` · ${t(language, 'common.active')}` : ''}
                </p>
              </div>
              <div className="flex gap-1 shrink-0 flex-wrap justify-end">
                {theme.id !== activeId && (
                  <Button size="sm" variant="outline" onClick={() => handleApply(theme)}>
                    <Check className="h-3 w-3 me-1" /> {t(language, 'common.apply')}
                  </Button>
                )}
                <Button size="sm" variant="ghost" onClick={() => startEdit(theme)}>{t(language, 'common.edit')}</Button>
                <Button size="sm" variant="ghost" onClick={() => handleDuplicate(theme)}>{t(language, 'set.duplicate')}</Button>
                <Button size="sm" variant="ghost" onClick={() => handleExport(theme)}>
                  <Download className="h-3 w-3 me-1" /> .nrvtheme
                </Button>
                <Button size="sm" variant="ghost" onClick={() => handleDelete(theme.id)}>{t(language, 'common.delete')}</Button>
              </div>
            </div>
          ))}
          <div className="flex gap-2 pt-2">
            <Button variant="outline" onClick={() => fileRef.current?.click()}>
              <Upload className="h-4 w-4 me-2" /> {t(language, 'set.importTheme')}
            </Button>
            <input ref={fileRef} type="file" accept=".nrvtheme,.json,application/json" className="hidden" onChange={handleImportFile} />
          </div>
        </CardContent>
      </Card>

      {draft && (
        <Card>
          <CardHeader>
            <CardTitle>
              {tf(language, 'set.editing', { name: draft.name })}
              {dirty ? ` (${t(language, 'set.unsaved')})` : ''}
            </CardTitle>
            <CardDescription>{t(language, 'set.colorDesc')}</CardDescription>
          </CardHeader>
          <CardContent className="space-y-6">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <div>
                <label className="text-sm font-medium">{t(language, 'common.name')}</label>
                <input
                  value={draft.name}
                  onChange={(e) => { setDraft({ ...draft, name: e.target.value }); setDirty(true) }}
                  className="mt-1 w-full rounded-lg border border-input bg-background px-3 py-2 text-sm"
                />
              </div>
              <div>
                <label className="text-sm font-medium">{t(language, 'set.base')}</label>
                <Select
                  value={draft.is_dark ? 'dark' : 'light'}
                  onChange={(e) => { setDraft({ ...draft, is_dark: e.target.value === 'dark' }); setDirty(true) }}
                  options={[
                    { value: 'dark', label: t(language, 'set.darkBase') },
                    { value: 'light', label: t(language, 'set.lightBase') },
                  ]}
                />
              </div>
              <div>
                <label className="text-sm font-medium">{t(language, 'set.radius')}</label>
                <input
                  value={draft.colors.radius}
                  onChange={(e) => { setDraft({ ...draft, colors: { ...draft.colors, radius: e.target.value } }); setDirty(true) }}
                  placeholder="0.75rem"
                  className="mt-1 w-full rounded-lg border border-input bg-background px-3 py-2 text-sm font-mono"
                  dir="ltr"
                />
              </div>
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-3">
              {THEME_COLOR_FIELDS.map((field) => (
                <label key={field} className="flex items-center gap-2 p-2 rounded-lg border border-border/50 cursor-pointer hover:bg-accent">
                  <input type="color" value={cssToHex(draft.colors[field])} onChange={(e) => setColor(field, e.target.value)} className="w-8 h-8 rounded cursor-pointer bg-transparent border-none p-0" />
                  <span className="min-w-0">
                    <span className="block text-xs font-medium truncate">{field.replace(/_/g, ' ')}</span>
                    <span className="block text-[11px] font-mono text-muted-foreground truncate" dir="ltr">{draft.colors[field]}</span>
                  </span>
                </label>
              ))}
            </div>

            <div>
              <p className="text-sm font-medium mb-2">{t(language, 'set.livePreview')}</p>
              <div className="rounded-xl border p-4 space-y-3" style={{ ...themeVars(draft), backgroundColor: 'hsl(var(--background))', color: 'hsl(var(--foreground))', borderColor: 'hsl(var(--border))' }}>
                <div className="flex items-center justify-between">
                  <p className="font-bold">{t(language, 'set.previewCard')}</p>
                  <span className="text-xs px-2 py-0.5 rounded-full" style={{ backgroundColor: 'hsl(var(--primary))', color: 'hsl(var(--primary-foreground))' }}>{t(language, 'set.badge')}</span>
                </div>
                <p className="text-sm" style={{ color: 'hsl(var(--muted-foreground))' }}>{t(language, 'set.mutedText')}</p>
                <div className="flex gap-2">
                  <span className="px-3 py-1.5 rounded-lg text-sm font-medium" style={{ backgroundColor: 'hsl(var(--primary))', color: 'hsl(var(--primary-foreground))' }}>{t(language, 'set.primaryButton')}</span>
                  <span className="px-3 py-1.5 rounded-lg text-sm font-medium" style={{ backgroundColor: 'hsl(var(--secondary))', color: 'hsl(var(--secondary-foreground))' }}>{t(language, 'set.secondary')}</span>
                  <span className="px-3 py-1.5 rounded-lg text-sm font-medium" style={{ backgroundColor: 'hsl(var(--destructive))', color: 'hsl(var(--destructive-foreground))' }}>{t(language, 'set.dangerLabel')}</span>
                </div>
                <input placeholder={t(language, 'set.inputField')} readOnly className="w-full px-3 py-2 text-sm rounded-lg outline-none" style={{ backgroundColor: 'hsl(var(--background))', border: '1px solid hsl(var(--input))', color: 'hsl(var(--foreground))' }} />
                <div className="h-2 rounded-full overflow-hidden" style={{ backgroundColor: 'hsl(var(--muted))' }}>
                  <div className="h-full rounded-full" style={{ width: '62%', backgroundColor: 'hsl(var(--primary))' }} />
                </div>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button onClick={handleSave} disabled={!dirty}>
                <Plus className="h-4 w-4 me-2" /> {t(language, 'set.saveTheme')}
              </Button>
              <Button
                variant="outline"
                onClick={async () => {
                  // Save first so the app-wide theme always matches what is on disk.
                  if (dirty) {
                    await handleSave()
                    const saved = useStore.getState().userThemes.find((theme) => theme.id === draft.id)
                    if (saved) await handleApply(saved)
                  } else {
                    await handleApply(draft)
                  }
                }}
              >
                {t(language, 'set.applyNow')}
              </Button>
              {dirty && <span className="text-xs text-muted-foreground self-center">{t(language, 'set.unsavedNote')}</span>}
            </div>
          </CardContent>
        </Card>
      )}
    </div>
  )
}
