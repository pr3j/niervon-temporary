'use client'
import { NavLink, useLocation } from 'react-router-dom'
import { cn } from '@/utils/helpers'
import {
  ArrowLeftRight,
  BarChart3,
  Brain,
  Calculator,
  ChevronLeft,
  ChevronRight,
  CreditCard,
  FileText,
  HelpCircle,
  LayoutDashboard,
  PiggyBank,
  Receipt,
  Repeat,
  Settings,
  TrendingUp,
  Users,
} from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { useStore } from '@/store'
import { t } from '@/i18n/dict'
import { SIDEBAR_WIDTH, type SidebarMode } from '@/hooks/useSidebarMode'

const navigation = [
  { key: 'nav.dashboard', href: '/', Icon: LayoutDashboard },
  { key: 'nav.accounts', href: '/accounts', Icon: CreditCard },
  { key: 'nav.transactions', href: '/transactions', Icon: ArrowLeftRight },
  { key: 'nav.recurring', href: '/recurring', Icon: Repeat },
  { key: 'nav.forecast', href: '/forecast', Icon: TrendingUp },
  { key: 'nav.scenarios', href: '/scenarios', Icon: Brain },
  { key: 'nav.loansAssets', href: '/loans-assets', Icon: Calculator },
  { key: 'nav.invoices', href: '/invoices', Icon: FileText },
  { key: 'nav.bills', href: '/bills', Icon: Receipt },
  { key: 'nav.payroll', href: '/payroll', Icon: Users },
  { key: 'nav.budgets', href: '/budgets', Icon: PiggyBank },
  { key: 'nav.reports', href: '/reports', Icon: BarChart3 },
  { key: 'nav.settings', href: '/settings', Icon: Settings },
]

export function Sidebar({ mode, onToggle }: { mode: SidebarMode; onToggle: () => void }) {
  const location = useLocation()
  const language = useStore((s) => s.language)

  const showIcons = mode !== 'labels'
  const showLabels = mode !== 'icons'
  const collapsed = mode === 'icons'

  return (
    <aside
      className={cn(
        'fixed start-0 top-0 z-40 h-screen bg-card border-e border-border transition-all duration-300',
        'flex flex-col overflow-hidden'
      )}
      style={{ width: SIDEBAR_WIDTH[mode] }}
      aria-label={t(language, 'sidebar.mainNav')}
    >
      <div
        className={cn(
          'flex h-16 shrink-0 items-center gap-2 border-b border-border px-4',
          collapsed && 'justify-center px-0'
        )}
      >
        <NavLink
          to="/"
          aria-label={t(language, 'sidebar.home')}
          className={cn('flex min-w-0 items-center gap-3', collapsed && 'mx-auto')}
        >
          <img src="/logo.png" alt="Niervon" className="h-8 w-8 shrink-0 rounded-xl object-contain" />
          {showLabels && (
            <span className="truncate font-display text-xl font-bold text-foreground">Niervon</span>
          )}
        </NavLink>
        {!collapsed && (
          <Button
            variant="ghost"
            size="icon"
            onClick={onToggle}
            aria-label={t(language, 'sidebar.collapse')}
            className="ms-auto h-8 w-8 shrink-0"
          >
            <ChevronLeft className="h-4 w-4 rtl:rotate-180" />
          </Button>
        )}
      </div>

      <nav className="flex-1 space-y-1 overflow-y-auto p-3" role="navigation" aria-label={t(language, 'sidebar.primary')}>
        {navigation.map((item) => {
          const isActive =
            location.pathname === item.href || (item.href !== '/' && location.pathname.startsWith(item.href))
          const name = t(language, item.key)
          return (
            <NavLink
              key={item.href}
              to={item.href}
              className={cn(
                'flex items-center gap-3 rounded-lg px-3 py-2.5 text-sm font-medium transition-all duration-200',
                'focus-ring',
                isActive
                  ? 'bg-primary/10 text-primary border border-primary/20'
                  : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
                collapsed && 'justify-center px-0'
              )}
              aria-current={isActive ? 'page' : undefined}
              title={showLabels ? undefined : name}
            >
              {showIcons && (
                <item.Icon className={cn('h-5 w-5 shrink-0', isActive && 'text-primary')} aria-hidden="true" />
              )}
              {showLabels && <span className="truncate">{name}</span>}
            </NavLink>
          )
        })}
      </nav>

      <div className="shrink-0 border-t border-border p-3">
        <NavLink
          to="/help"
          className={cn(
            'flex items-center gap-3 rounded-lg px-3 py-2.5 text-sm font-medium text-muted-foreground',
            'hover:bg-accent hover:text-accent-foreground transition-colors',
            collapsed && 'justify-center px-0'
          )}
          title={showLabels ? undefined : t(language, 'nav.help')}
        >
          {showIcons && <HelpCircle className="h-5 w-5 shrink-0" aria-hidden="true" />}
          {showLabels && <span className="truncate">{t(language, 'nav.help')}</span>}
        </NavLink>
        {collapsed && (
          <Button
            variant="ghost"
            size="icon"
            onClick={onToggle}
            aria-label={t(language, 'sidebar.expand')}
            className="mt-1 h-8 w-full"
          >
            <ChevronRight className="h-4 w-4 rtl:rotate-180" />
          </Button>
        )}
      </div>
    </aside>
  )
}
