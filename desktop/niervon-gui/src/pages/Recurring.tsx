'use client'
import * as React from 'react'
import { Card, CardContent } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, Trash2 } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import { getRecurringRules, createRecurringRule, deleteRecurringRule, RecurringRule } from '@/api'
import { getAccounts, Account } from '@/api'
import { useStore } from '@/store'
import { t, frequencyLabel } from '@/i18n/dict'

const FREQUENCIES: RecurringRule['frequency'][] = ['Weekly', 'Monthly', 'Yearly']

export function Recurring() {
  const { currency, language } = useStore()
  const [rules, setRules] = React.useState<RecurringRule[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [open, setOpen] = React.useState(false)
  const [formData, setFormData] = React.useState({
    description: '',
    amount: '',
    account_id: '',
    category_account_id: '',
    frequency: 'Monthly' as RecurringRule['frequency'],
    start_date: new Date().toISOString().split('T')[0],
    end_date: '',
  })

  React.useEffect(() => {
    loadData()
  }, [])

  const loadData = async () => {
    try {
      const [r, a] = await Promise.all([getRecurringRules(), getAccounts()])
      setRules(r)
      setAccounts(a)
    } catch (error) {
      console.error('Failed to load recurring rules:', error)
    }
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const rule = await createRecurringRule({
        id: crypto.randomUUID(),
        description: formData.description,
        amount_minor_units: parseMoney(formData.amount),
        currency,
        account_id: formData.account_id,
        category_account_id: formData.category_account_id,
        frequency: formData.frequency,
        start_date: formData.start_date,
        end_date: formData.end_date || null,
      })
      setRules([...rules, rule])
      setOpen(false)
      resetForm()
    } catch (error) {
      console.error('Failed to save rule:', error)
    }
  }

  const handleDelete = async (id: string) => {
    if (confirm(t(language, 'recurring.deleteConfirm'))) {
      try {
        await deleteRecurringRule(id)
        setRules(rules.filter((r) => r.id !== id))
      } catch (error) {
        console.error('Failed to delete rule:', error)
      }
    }
  }

  const resetForm = () => {
    setFormData({
      description: '',
      amount: '',
      account_id: '',
      category_account_id: '',
      frequency: 'Monthly',
      start_date: new Date().toISOString().split('T')[0],
      end_date: '',
    })
  }

  const accountLabel = (id: string) => {
    const account = accounts.find(a => a.id === id)
    return account ? `${account.code} · ${account.name}` : id.slice(0, 8)
  }

  const accountOptions = accounts.map(a => ({ value: a.id, label: `${a.code} · ${a.name}` }))

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.recT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.recS')}</p>
        </div>
        <Button onClick={() => { resetForm(); setOpen(true); }}>
          <Plus className="h-4 w-4 me-2" />
          {t(language, 'recurring.add')}
        </Button>
      </div>

      <Card>
        <CardContent className="pt-6">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t(language, 'common.name')}</TableHead>
                <TableHead>{t(language, 'common.amount')}</TableHead>
                <TableHead>{t(language, 'common.frequency')}</TableHead>
                <TableHead>{t(language, 'common.startDate')}</TableHead>
                <TableHead>{t(language, 'common.endDate')}</TableHead>
                <TableHead>{t(language, 'recurring.colFromTo')}</TableHead>
                <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rules.length > 0 ? (
                rules.map((rule) => (
                  <TableRow key={rule.id}>
                    <TableCell className="font-medium">{rule.description}</TableCell>
                    <TableCell className="font-mono text-rose-500">{formatMoney(rule.amount.minor_units, rule.amount.currency)}</TableCell>
                    <TableCell>
                      <Badge variant="secondary">{frequencyLabel(language, rule.frequency)}</Badge>
                    </TableCell>
                    <TableCell>{formatDate(rule.start_date)}</TableCell>
                    <TableCell>{rule.end_date ? formatDate(rule.end_date) : t(language, 'common.never')}</TableCell>
                    <TableCell className="text-xs">
                      {accountLabel(rule.account_id)} <span className="text-muted-foreground">/</span> {accountLabel(rule.category_account_id)}
                    </TableCell>
                    <TableCell className="text-end">
                      <Button variant="ghost" size="icon" onClick={() => handleDelete(rule.id)} aria-label={t(language, 'recurring.deleteAria')}>
                        <Trash2 className="h-4 w-4 text-rose-500" />
                      </Button>
                    </TableCell>
                  </TableRow>
                ))
              ) : (
                <TableRow>
                  <TableCell colSpan={7} className="text-center text-muted-foreground py-8">
                    {t(language, 'recurring.noResults')}
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </CardContent>
      </Card>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'recurring.newTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'recurring.newDesc')}</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit}>
            <div className="grid gap-4 py-4">
              <Input
                label={t(language, 'common.description')}
                value={formData.description}
                onChange={(e) => setFormData({ ...formData, description: e.target.value })}
                placeholder={t(language, 'recurring.descPh')}
                required
              />
              <Input
                label={t(language, 'common.amount')}
                type="number"
                step="0.01"
                value={formData.amount}
                onChange={(e) => setFormData({ ...formData, amount: e.target.value })}
                placeholder={t(language, 'recurring.amountPh')}
                required
              />
              <div className="grid grid-cols-2 gap-4">
                <Select
                  label={t(language, 'common.account')}
                  value={formData.account_id}
                  onChange={(e) => setFormData({ ...formData, account_id: e.target.value })}
                  options={accountOptions}
                  placeholder={t(language, 'transactions.selectAccount')}
                  required
                />
                <Select
                  label={t(language, 'transactions.categoryLabel')}
                  value={formData.category_account_id}
                  onChange={(e) => setFormData({ ...formData, category_account_id: e.target.value })}
                  options={accountOptions}
                  placeholder={t(language, 'transactions.selectAccount')}
                  required
                />
              </div>
              <Select
                label={t(language, 'common.frequency')}
                value={formData.frequency}
                onChange={(e) => setFormData({ ...formData, frequency: e.target.value as RecurringRule['frequency'] })}
                options={FREQUENCIES.map(f => ({ value: f, label: frequencyLabel(language, f) }))}
              />
              <div className="grid grid-cols-2 gap-4">
                <Input
                  label={t(language, 'common.startDate')}
                  type="date"
                  value={formData.start_date}
                  onChange={(e) => setFormData({ ...formData, start_date: e.target.value })}
                  required
                />
                <Input
                  label={t(language, 'recurring.endOptional')}
                  type="date"
                  value={formData.end_date}
                  onChange={(e) => setFormData({ ...formData, end_date: e.target.value })}
                />
              </div>
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{t(language, 'common.create')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
