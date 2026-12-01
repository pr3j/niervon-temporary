'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Badge } from '@/components/ui/Badge'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter } from '@/components/ui/Dialog'
import { Plus, Trash2, PiggyBank } from 'lucide-react'
import { formatMoney, parseMoney } from '@/utils/helpers'
import {
  getBudgets, createBudget, deleteBudget, getBudgetProgress,
  getAccounts, Budget, BudgetProgress, Account,
} from '@/api'
import { useStore } from '@/store'
import { t, tf } from '@/i18n/dict'

export function Budgets() {
  const { currency, language } = useStore()
  const [budgets, setBudgets] = React.useState<Budget[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [progress, setProgress] = React.useState<Record<string, BudgetProgress>>({})
  const [open, setOpen] = React.useState(false)
  const [form, setForm] = React.useState({ category_account_id: '', amount: '' })

  const load = React.useCallback(async () => {
    try {
      const [b, a] = await Promise.all([getBudgets(), getAccounts()])
      setBudgets(b)
      setAccounts(a)
      const entries = await Promise.all(
        b.map(async (x) => {
          try {
            return [x.id, await getBudgetProgress(x.id)] as const
          } catch (e) {
            console.error('Progress failed for budget', x.id, e)
            return null
          }
        }),
      )
      const map: Record<string, BudgetProgress> = {}
      for (const e of entries) {
        if (e) map[e[0]] = e[1]
      }
      setProgress(map)
    } catch (error) {
      console.error('Failed to load budgets:', error)
    }
  }, [])

  React.useEffect(() => {
    load()
  }, [load])

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const b = await createBudget({
        id: crypto.randomUUID(),
        category_account_id: form.category_account_id,
        amount_minor_units: parseMoney(form.amount),
        currency,
      })
      setBudgets([...budgets, b])
      setOpen(false)
      setForm({ category_account_id: '', amount: '' })
      load()
    } catch (error) {
      console.error('Failed to create budget:', error)
    }
  }

  const expenseAccounts = accounts.filter((a) => a.account_type === 'Expense')
  const accountName = (id: string) => accounts.find((a) => a.id === id)?.name ?? id.slice(0, 8)

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.budgetsT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.budgetsS')}</p>
        </div>
        <Button onClick={() => setOpen(true)}>
          <Plus className="h-4 w-4 me-2" /> {t(language, 'budgets.new')}
        </Button>
      </div>

      {budgets.length > 0 ? (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {budgets.map((b) => {
            const p = progress[b.id]
            const pct = p ? Math.min(100, Math.round(p.ratio * 100)) : 0
            return (
              <Card key={b.id} className={p?.over_budget ? 'border-rose-500/40' : ''}>
                <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
                  <CardTitle className="text-base">{accountName(b.category_account_id)}</CardTitle>
                  <div className="flex items-center gap-2">
                    {p && (
                      <Badge variant={p.over_budget ? 'destructive' : pct >= 80 ? 'warning' : 'success'}>
                        {p.over_budget ? t(language, 'budgets.over') : tf(language, 'budgets.used', { n: pct })}
                      </Badge>
                    )}
                    <Button
                      variant="ghost" size="icon" aria-label={t(language, 'budgets.deleteAria')}
                      onClick={async () => {
                        if (!confirm(t(language, 'budgets.deleteConfirm'))) return
                        try {
                          await deleteBudget(b.id)
                          setBudgets(budgets.filter((x) => x.id !== b.id))
                        } catch (error) {
                          console.error('Failed to delete budget:', error)
                        }
                      }}
                    >
                      <Trash2 className="h-4 w-4 text-rose-500" />
                    </Button>
                  </div>
                </CardHeader>
                <CardContent>
                  <div className="flex justify-between text-sm mb-1 gap-2">
                    <span className="text-muted-foreground">
                      {tf(language, 'budgets.spent', {
                        spent: p ? formatMoney(p.spent_minor_units, p.currency) : '-',
                        total: formatMoney(b.amount.minor_units, b.amount.currency),
                      })}
                    </span>
                    <span className="font-mono">
                      {tf(language, 'budgets.left', { n: p ? formatMoney(p.remaining_minor_units, p.currency) : '-' })}
                    </span>
                  </div>
                  <div className="h-2 bg-muted rounded-full overflow-hidden">
                    <div
                      className={`h-full rounded-full transition-all ${p?.over_budget ? 'bg-rose-500' : 'bg-primary'}`}
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </CardContent>
              </Card>
            )
          })}
        </div>
      ) : (
        <Card>
          <CardContent className="py-12 text-center text-muted-foreground">
            <PiggyBank className="h-12 w-12 mx-auto mb-3 opacity-50" />
            <p>{t(language, 'budgets.none')}</p>
          </CardContent>
        </Card>
      )}

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'budgets.newTitle')}</DialogTitle>
            <CardDescription>{t(language, 'budgets.desc')}</CardDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit}>
            <div className="grid gap-4 py-4">
              <Select
                label={t(language, 'budgets.expenseCategory')} value={form.category_account_id}
                onChange={(e) => setForm({ ...form, category_account_id: e.target.value })}
                options={expenseAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'payroll.selectExpense')} required
              />
              <Input label={t(language, 'budgets.amountLabel')} type="number" step="0.01" value={form.amount} onChange={(e) => setForm({ ...form, amount: e.target.value })} required />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'budgets.create')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
