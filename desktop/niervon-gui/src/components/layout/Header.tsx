'use client'
import * as React from 'react'
import { useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/Button'
import { Avatar, AvatarFallback } from '@/components/ui/Avatar'
import { Badge } from '@/components/ui/Badge'
import { Sun, Moon, Bell, Search, CheckCheck, X } from 'lucide-react'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
} from '@/components/ui/Dialog'
import { Input } from '@/components/ui/Input'
import { useStore } from '@/store'
import { t, tf, frequencyLabel } from '@/i18n/dict'
import { CURRENCIES } from '@/utils/currencies'
import { formatMoney, formatDate } from '@/utils/helpers'
import {
  getNotifications, getSuggestions, markNotificationRead, persistToSqlite,
  type Notification,
} from '@/api'

interface PaletteItem {
  id: string
  kind: 'page' | 'action' | 'account' | 'transaction' | 'invoice' | 'loan' | 'asset' | 'rule'
  label: string
  hint?: string
  run: () => void | Promise<void>
}

const IS_MAC =
  typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.userAgent || navigator.platform)

export function Header() {
  const { theme, setTheme, currency, setCurrency, language } = useStore()
  const navigate = useNavigate()
  const [commandOpen, setCommandOpen] = React.useState(false)
  const [query, setQuery] = React.useState('')
  const [activeIdx, setActiveIdx] = React.useState(0)
  const [notifOpen, setNotifOpen] = React.useState(false)
  const [notifications, setNotifications] = React.useState<Notification[]>([])
  const [suggestions, setSuggestions] = React.useState<Notification[]>([])
  const notifRef = React.useRef<HTMLDivElement>(null)

  const refreshNotifs = React.useCallback(async () => {
    try {
      const [n, s] = await Promise.all([
        getNotifications().catch(() => [] as Notification[]),
        getSuggestions().catch(() => [] as Notification[]),
      ])
      setNotifications(n)
      setSuggestions(s)
    } catch {
      /* backend unreachable, bell stays quiet rather than fake */
    }
  }, [])

  React.useEffect(() => {
    refreshNotifs()
    const t = setInterval(refreshNotifs, 60_000)
    return () => clearInterval(t)
  }, [refreshNotifs])

  // Close dropdown on outside click
  React.useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (notifRef.current && !notifRef.current.contains(e.target as Node)) {
        setNotifOpen(false)
      }
    }
    document.addEventListener('mousedown', onClick)
    return () => document.removeEventListener('mousedown', onClick)
  }, [])

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
        e.preventDefault()
        setCommandOpen(true)
      }
    }
    document.addEventListener('keydown', onKey)
    return () => document.removeEventListener('keydown', onKey)
  }, [])

  const runAction = (action?: string | null) => {
    if (!action) return
    if (action.startsWith('navigate:')) {
      navigate(action.slice('navigate:'.length))
      setNotifOpen(false)
      setCommandOpen(false)
    }
  }

  const dismiss = async (id: string) => {
    try {
      await markNotificationRead(id)
    } catch (e) {
      console.error('Failed to dismiss notification:', e)
    }
    setNotifications((prev) => prev.filter((n) => n.id !== id))
    setSuggestions((prev) => prev.filter((n) => n.id !== id))
  }

  const dismissAll = async () => {
    const ids = [...notifications, ...suggestions].map((n) => n.id)
    await Promise.all(ids.map((id) => markNotificationRead(id).catch(() => {})))
    setNotifications([])
    setSuggestions([])
  }

  // ---- Command palette items ----
  const paletteItems: PaletteItem[] = React.useMemo(() => {
    const s = useStore.getState()
    const L = s.language
    const items: PaletteItem[] = [
      { id: 'go-dash', kind: 'page', label: t(L, 'nav.dashboard'), hint: t(L, 'header.hintPage'), run: () => navigate('/') },
      { id: 'go-accounts', kind: 'page', label: t(L, 'nav.accounts'), hint: t(L, 'header.hintPage'), run: () => navigate('/accounts') },
      { id: 'go-tx', kind: 'page', label: t(L, 'nav.transactions'), hint: t(L, 'header.hintPage'), run: () => navigate('/transactions') },
      { id: 'go-rec', kind: 'page', label: t(L, 'nav.recurring'), hint: t(L, 'header.hintPage'), run: () => navigate('/recurring') },
      { id: 'go-forecast', kind: 'page', label: t(L, 'nav.forecast'), hint: t(L, 'header.hintPage'), run: () => navigate('/forecast') },
      { id: 'go-scen', kind: 'page', label: t(L, 'nav.scenarios'), hint: t(L, 'header.hintPage'), run: () => navigate('/scenarios') },
      { id: 'go-loans', kind: 'page', label: t(L, 'nav.loansAssets'), hint: t(L, 'header.hintPage'), run: () => navigate('/loans-assets') },
      { id: 'go-inv', kind: 'page', label: t(L, 'nav.invoices'), hint: t(L, 'header.hintPage'), run: () => navigate('/invoices') },
      { id: 'go-bills', kind: 'page', label: t(L, 'nav.bills'), hint: t(L, 'header.hintPage'), run: () => navigate('/bills') },
      { id: 'go-payroll', kind: 'page', label: t(L, 'nav.payroll'), hint: t(L, 'header.hintPage'), run: () => navigate('/payroll') },
      { id: 'go-budgets', kind: 'page', label: t(L, 'nav.budgets'), hint: t(L, 'header.hintPage'), run: () => navigate('/budgets') },
      { id: 'go-rep', kind: 'page', label: t(L, 'nav.reports'), hint: t(L, 'header.hintPage'), run: () => navigate('/reports') },
      { id: 'go-settings', kind: 'page', label: t(L, 'nav.settings'), hint: t(L, 'header.hintPage'), run: () => navigate('/settings') },
      {
        id: 'act-save', kind: 'action', label: t(L, 'set.saveNow'), hint: t(L, 'header.hintAction'),
        run: async () => {
          await persistToSqlite().catch((e) => console.error('Save failed:', e))
        },
      },
    ]
    for (const a of s.accounts) {
      items.push({
        id: `account:${a.id}`, kind: 'account',
        label: `${a.code} · ${a.name}`, hint: t(L, 'header.hintAccount'),
        run: () => navigate('/accounts'),
      })
    }
    for (const tx of s.transactions.slice(-50)) {
      items.push({
        id: `tx:${tx.id}`, kind: 'transaction',
        label: tx.description, hint: `${tx.date} · ${formatMoney(tx.amount.minor_units, tx.amount.currency)}`,
        run: () => navigate('/transactions'),
      })
    }
    for (const i of s.invoices) {
      items.push({
        id: `inv:${i.id}`, kind: 'invoice',
        label: tf(L, 'header.invoiceItem', { id: i.id.slice(0, 8) }), hint: t(L, 'header.hintInvoice'),
        run: () => navigate('/invoices'),
      })
    }
    for (const l of s.loans) {
      items.push({
        id: `loan:${l.id}`, kind: 'loan',
        label: tf(L, 'header.loanItem', { id: l.id.slice(0, 8) }), hint: t(L, 'header.hintLoan'),
        run: () => navigate('/loans-assets'),
      })
    }
    for (const r of s.recurringRules) {
      items.push({
        id: `rule:${r.id}`, kind: 'rule',
        label: r.description, hint: tf(L, 'header.ruleItem', { frequency: frequencyLabel(L, r.frequency) }),
        run: () => navigate('/recurring'),
      })
    }
    return items
  }, [navigate, commandOpen, language])

  const filtered = React.useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return paletteItems.slice(0, 12)
    return paletteItems.filter((i) => i.label.toLowerCase().includes(q)).slice(0, 12)
  }, [paletteItems, query])

  React.useEffect(() => setActiveIdx(0), [query, commandOpen])

  const onPaletteKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      setCommandOpen(false)
    } else if (e.key === 'ArrowDown') {
      e.preventDefault()
      setActiveIdx((i) => Math.min(filtered.length - 1, i + 1))
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      setActiveIdx((i) => Math.max(0, i - 1))
    } else if (e.key === 'Enter') {
      const item = filtered[activeIdx]
      if (item) {
        setCommandOpen(false)
        setQuery('')
        item.run()
      }
    }
  }

  const unread = notifications.length + suggestions.length

  return (
    <header className="sticky top-0 z-30 h-16 bg-background/80 backdrop-blur-xl border-b border-border w-full">
      <div className="flex h-full items-center justify-between px-4 md:px-6 gap-4">
        <div className="flex items-center gap-4 flex-1 min-w-0">
          <div className="relative hidden sm:block flex-1 max-w-xl">
            <Search className="absolute start-3 top-1/2 -translate-y-1/2 h-4 w-4 text-muted-foreground" />
            <Input
              placeholder={t(language, 'header.searchPh')}
              className="w-full ps-9 pe-10 bg-transparent"
              onClick={() => setCommandOpen(true)}
              readOnly
            />
            <kbd className="absolute end-2 top-1/2 -translate-y-1/2 text-xs text-muted-foreground px-1.5 py-0.5 rounded bg-muted">
              {IS_MAC ? '⌘K' : 'Ctrl K'}
            </kbd>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="icon"
            onClick={() => setTheme(theme === 'dark' ? 'light' : 'dark')}
            aria-label={theme === 'dark' ? t(language, 'header.switchLight') : t(language, 'header.switchDark')}
          >
            {theme === 'dark' ? <Sun className="h-5 w-5" /> : <Moon className="h-5 w-5" />}
          </Button>

          <div className="relative" ref={notifRef}>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t(language, 'header.notificationsAria')}
              onClick={() => {
                setNotifOpen((o) => !o)
                refreshNotifs()
              }}
            >
              <Bell className="h-5 w-5" />
              {unread > 0 && (
                <span className="absolute -top-0.5 -end-0.5 min-w-5 h-5 px-1 rounded-full bg-rose-500 text-white text-[11px] font-bold flex items-center justify-center">
                  {unread > 9 ? '9+' : unread}
                </span>
              )}
            </Button>

            {notifOpen && (
              <div
                className="absolute end-0 top-11 w-96 max-w-[90vw] max-h-[70vh] overflow-y-auto rounded-xl border border-border shadow-2xl z-50"
                style={{ backgroundColor: 'hsl(var(--card))', color: 'hsl(var(--card-foreground))' }}
              >
                <div
                  className="flex items-center justify-between px-4 py-3 border-b border-border sticky top-0"
                  style={{ backgroundColor: 'hsl(var(--card))' }}
                >
                  <p className="font-semibold text-sm">{t(language, 'header.notifs')}</p>
                  {unread > 0 && (
                    <Button variant="ghost" size="sm" onClick={dismissAll}>
                      <CheckCheck className="h-4 w-4 me-1" /> {t(language, 'header.clearAll')}
                    </Button>
                  )}
                </div>
                {unread === 0 ? (
                  <p className="px-4 py-8 text-center text-sm text-muted-foreground">
                    {t(language, 'header.allClear')}
                  </p>
                ) : (
                  <div className="p-2 space-y-1">
                    {suggestions.map((n) => (
                      <NotifRow key={n.id} n={n} lang={language} onOpen={runAction} onDismiss={dismiss} accent />
                    ))}
                    {notifications.map((n) => (
                      <NotifRow key={n.id} n={n} lang={language} onOpen={runAction} onDismiss={dismiss} />
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>

          <Dialog open={commandOpen} onOpenChange={(o) => { setCommandOpen(o); if (!o) setQuery('') }}>
            <DialogContent className="max-w-2xl p-0 overflow-hidden">
              <DialogHeader className="px-4 pt-4">
                <DialogTitle>{t(language, 'header.paletteTitle')}</DialogTitle>
                <DialogDescription>{t(language, 'header.paletteDesc')}</DialogDescription>
              </DialogHeader>
              <div className="px-4">
                <Input
                  placeholder={t(language, 'header.palettePh')}
                  autoFocus
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={onPaletteKey}
                />
              </div>
              <div className="max-h-80 overflow-y-auto p-2">
                {filtered.length === 0 ? (
                  <p className="px-3 py-6 text-center text-sm text-muted-foreground">{t(language, 'header.noMatches')}</p>
                ) : (
                  filtered.map((item, i) => (
                    <button
                      key={item.id}
                      onClick={() => {
                        setCommandOpen(false)
                        setQuery('')
                        item.run()
                      }}
                      onMouseEnter={() => setActiveIdx(i)}
                      className={`w-full flex items-center justify-between gap-3 px-3 py-2.5 rounded-lg text-start text-sm transition-colors ${i === activeIdx ? 'bg-primary/10 text-primary' : 'text-foreground hover:bg-accent'}`}
                    >
                      <span className="font-medium truncate">{item.label}</span>
                      {item.hint && (
                        <Badge variant="secondary" className="shrink-0 text-[11px]">{item.hint}</Badge>
                      )}
                    </button>
                  ))
                )}
              </div>
            </DialogContent>
          </Dialog>

          <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 rounded-lg bg-muted">
            <span className="text-sm font-mono text-muted-foreground">{currency}</span>
            <select
              value={currency}
              onChange={(e) => setCurrency(e.target.value)}
              className="bg-transparent border-none text-sm font-medium text-foreground focus:outline-none cursor-pointer"
              aria-label={t(language, 'header.selectCurrency')}
            >
              {CURRENCIES.map((c) => (
                <option key={c.code} value={c.code}>
                  {c.code}
                </option>
              ))}
            </select>
          </div>

          <Avatar className="h-8 w-8">
            <AvatarFallback>
              <span className="text-xs font-bold">U</span>
            </AvatarFallback>
          </Avatar>
        </div>
      </div>
    </header>
  )
}

/** Backend sends a template code plus positional params; render it locally. */
function notificationVars(n: Notification): Record<string, string> {
  const p = n.params ?? []
  const money = (minor?: string, code?: string) =>
    minor !== undefined && code ? formatMoney(Number(minor), code) : ''
  switch (n.code) {
    case 'lowBalance':
      return { account: p[0] ?? '', balance: money(p[1], p[2]), threshold: money(p[3], p[2]) }
    case 'upcomingBill':
      return { description: p[0] ?? '', amount: money(p[1], p[2]), date: p[3] ? formatDate(p[3]) : '' }
    case 'overBudget':
      return { spent: money(p[0], p[2]), total: money(p[1], p[2]) }
    case 'anomaly':
      return { id: p[0] ?? '', z: p[1] ?? '' }
    case 'goalReached':
      return { name: p[0] ?? '', amount: money(p[1], p[2]) }
    case 'goalProgress':
      return {
        name: p[0] ?? '',
        saved: money(p[1], p[4]),
        target: money(p[2], p[4]),
        remaining: money(p[3], p[4]),
      }
    case 'goalThreat':
      return {
        outflow: money(p[0], p[4]),
        remaining: money(p[1], p[4]),
        name: p[2] ?? '',
        liquid: money(p[3], p[4]),
      }
    case 'goalMissing':
      return { id: p[0] ?? '' }
    case 'goalBudget':
      return { budget: p[0] ?? '', goal: p[1] ?? '' }
    default:
      return {}
  }
}

function notificationCopy(n: Notification, lang: string) {
  if (!n.code) return { title: n.title, message: n.message }
  const titleKey = `notif.${n.code}.title`
  const msgKey = `notif.${n.code}.msg`
  const title = t(lang, titleKey)
  if (title === titleKey) return { title: n.title, message: n.message }
  return { title, message: tf(lang, msgKey, notificationVars(n)) }
}

function NotifRow({
  n, lang, onOpen, onDismiss, accent,
}: {
  n: Notification
  lang: string
  onOpen: (action?: string | null) => void
  onDismiss: (id: string) => void
  accent?: boolean
}) {
  const copy = notificationCopy(n, lang)
  const kindLabel =
    n.kind === 'suggestion'
      ? t(lang, 'header.suggestion')
      : n.kind === 'warning'
        ? t(lang, 'header.kindWarning')
        : n.kind === 'success'
          ? t(lang, 'header.kindSuccess')
          : t(lang, 'header.kindInfo')
  return (
    <div className={`flex items-start gap-2 p-3 rounded-lg border ${accent ? 'border-primary/20 bg-primary/5' : 'border-border/50'}`}>
      <div className="flex-1 min-w-0">
        <button className="text-start w-full" onClick={() => onOpen(n.action)}>
          <p className="text-sm font-semibold leading-tight">{copy.title}</p>
          <p className="text-xs text-muted-foreground mt-0.5 leading-snug">{copy.message}</p>
        </button>
        <p className="text-[11px] text-muted-foreground mt-1">
          {kindLabel}
          {n.action?.startsWith('navigate:') ? ` · ${t(lang, 'header.clickToOpen')}` : ''}
        </p>
      </div>
      <Button variant="ghost" size="sm" onClick={() => onDismiss(n.id)} aria-label={t(lang, 'header.dismissAria')}>
        <X className="h-4 w-4" />
      </Button>
    </div>
  )
}
