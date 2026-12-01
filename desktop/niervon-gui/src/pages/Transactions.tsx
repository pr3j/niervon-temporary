'use client'
import * as React from 'react'
import { Card, CardContent } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, Search, Trash2, ChevronLeft, ChevronRight } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import { getTransactions, createTransaction, deleteTransaction, getAccounts, Transaction, Account } from '@/api'
import { useStore } from '@/store'
import { t, tf } from '@/i18n/dict'

export function Transactions() {
  const { currency, language } = useStore()
  const [transactions, setTransactions] = React.useState<Transaction[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [open, setOpen] = React.useState(false)
  const [formData, setFormData] = React.useState({
    date: new Date().toISOString().split('T')[0],
    description: '',
    amount: '',
    account_id: '',
    category_account_id: '',
  })
  const [search, setSearch] = React.useState('')
  const [page, setPage] = React.useState(1)
  const pageSize = 10

  React.useEffect(() => {
    loadData()
  }, [])

  const loadData = async () => {
    try {
      const [txs, accts] = await Promise.all([getTransactions(), getAccounts()])
      setTransactions(txs)
      setAccounts(accts)
    } catch (error) {
      console.error('Failed to load transactions:', error)
    }
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const tx = await createTransaction({
        date: formData.date,
        description: formData.description,
        amount_minor_units: parseMoney(formData.amount),
        currency,
        account_id: formData.account_id,
        category_account_id: formData.category_account_id,
      })
      setTransactions([tx, ...transactions])
      setOpen(false)
      resetForm()
    } catch (error) {
      console.error('Failed to save transaction:', error)
    }
  }

  const resetForm = () => {
    setFormData({
      date: new Date().toISOString().split('T')[0],
      description: '',
      amount: '',
      account_id: '',
      category_account_id: '',
    })
  }

  // Posted ledger entries are immutable, so a correction means delete and re-record.
  const handleDelete = async (id: string) => {
    if (confirm(t(language, 'transactions.deleteConfirm'))) {
      try {
        await deleteTransaction(id)
        setTransactions(transactions.filter(tx => tx.id !== id))
      } catch (error) {
        console.error('Failed to delete transaction:', error)
      }
    }
  }

  const accountLabel = (id: string) => {
    const account = accounts.find(a => a.id === id)
    return account ? `${account.code} · ${account.name}` : id.slice(0, 8)
  }

  const filtered = transactions.filter(tx =>
    tx.description.toLowerCase().includes(search.toLowerCase()) ||
    tx.amount.minor_units.toString().includes(search)
  )

  const paginated = filtered.slice((page - 1) * pageSize, page * pageSize)
  const totalPages = Math.ceil(filtered.length / pageSize)

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.txT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.txS')}</p>
        </div>
        <Button onClick={() => { resetForm(); setOpen(true); }}>
          <Plus className="h-4 w-4 me-2" />
          {t(language, 'transactions.new')}
        </Button>
      </div>

      <Card>
        <CardContent className="pt-6">
          <div className="flex flex-col sm:flex-row gap-4 mb-6">
            <div className="relative flex-1 max-w-sm">
              <Search className="absolute start-3 top-1/2 -translate-y-1/2 h-4 w-4 text-muted-foreground" />
              <Input
                placeholder={t(language, 'transactions.searchPh')}
                value={search}
                onChange={(e) => { setSearch(e.target.value); setPage(1); }}
                className="ps-9"
              />
            </div>
          </div>

          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t(language, 'common.date')}</TableHead>
                <TableHead>{t(language, 'common.description')}</TableHead>
                <TableHead>{t(language, 'common.account')}</TableHead>
                <TableHead>{t(language, 'common.category')}</TableHead>
                <TableHead className="text-end">{t(language, 'common.amount')}</TableHead>
                <TableHead>{t(language, 'common.status')}</TableHead>
                <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {paginated.length > 0 ? (
                paginated.map((tx) => (
                  <TableRow key={tx.id}>
                    <TableCell>{formatDate(tx.date)}</TableCell>
                    <TableCell className="font-medium">{tx.description}</TableCell>
                    <TableCell className="text-xs">{accountLabel(tx.account_id)}</TableCell>
                    <TableCell className="text-xs">{accountLabel(tx.category_account_id)}</TableCell>
                    <TableCell className="text-end font-mono text-rose-500">{formatMoney(tx.amount.minor_units, tx.amount.currency)}</TableCell>
                    <TableCell>
                      <Badge variant="success">{t(language, 'common.posted')}</Badge>
                    </TableCell>
                    <TableCell className="text-end">
                      <Button variant="ghost" size="icon" onClick={() => handleDelete(tx.id)} aria-label={t(language, 'transactions.deleteAria')}>
                        <Trash2 className="h-4 w-4 text-rose-500" />
                      </Button>
                    </TableCell>
                  </TableRow>
                ))
              ) : (
                <TableRow>
                  <TableCell colSpan={7} className="text-center text-muted-foreground py-8">
                    {t(language, 'transactions.noResults')}
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>

          {totalPages > 1 && (
            <div className="flex items-center justify-center gap-2 mt-6">
              <Button variant="outline" size="sm" onClick={() => setPage(p => Math.max(1, p - 1))} disabled={page === 1}>
                <ChevronLeft className="h-4 w-4 rtl:rotate-180" />
              </Button>
              <span className="px-4 text-sm text-muted-foreground">
                {tf(language, 'common.pageOf', { page, total: totalPages })}
              </span>
              <Button variant="outline" size="sm" onClick={() => setPage(p => Math.min(totalPages, p + 1))} disabled={page === totalPages}>
                <ChevronRight className="h-4 w-4 rtl:rotate-180" />
              </Button>
            </div>
          )}
        </CardContent>
      </Card>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'transactions.newTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'transactions.newDesc')}</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit}>
            <div className="grid gap-4 py-4">
              <Input
                label={t(language, 'common.date')}
                type="date"
                value={formData.date}
                onChange={(e) => setFormData({ ...formData, date: e.target.value })}
                required
              />
              <Input
                label={t(language, 'common.description')}
                value={formData.description}
                onChange={(e) => setFormData({ ...formData, description: e.target.value })}
                placeholder={t(language, 'transactions.descPh')}
                required
              />
              <Input
                label={t(language, 'common.amount')}
                type="number"
                step="0.01"
                value={formData.amount}
                onChange={(e) => setFormData({ ...formData, amount: e.target.value })}
                placeholder={t(language, 'transactions.amountPh')}
                required
              />
              <Select
                label={t(language, 'transactions.accountLabel')}
                value={formData.account_id}
                onChange={(e) => setFormData({ ...formData, account_id: e.target.value })}
                options={accounts.map(a => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'transactions.selectAccount')}
                required
              />
              <Select
                label={t(language, 'transactions.categoryLabel')}
                value={formData.category_account_id}
                onChange={(e) => setFormData({ ...formData, category_account_id: e.target.value })}
                options={accounts.map(a => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'transactions.selectAccount')}
                required
              />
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
