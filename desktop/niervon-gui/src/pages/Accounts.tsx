'use client'
import * as React from 'react'
import { Card, CardContent } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, CreditCard, Building, Landmark, TrendingUp, Minus, Edit, Trash2 } from 'lucide-react'
import { getAccounts, createAccount, updateAccount, deleteAccount, Account } from '@/api'
import { useStore } from '@/store'
import { t, accountTypeLabel } from '@/i18n/dict'

const ACCOUNT_TYPES: Account['account_type'][] = ['Asset', 'Liability', 'Equity', 'Revenue', 'Expense']

export function Accounts() {
  const { language } = useStore()
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [open, setOpen] = React.useState(false)
  const [editing, setEditing] = React.useState<Account | null>(null)
  const [formData, setFormData] = React.useState({
    code: '',
    name: '',
    account_type: 'Asset' as Account['account_type'],
  })
  const [search, setSearch] = React.useState('')
  const [typeFilter, setTypeFilter] = React.useState('')

  React.useEffect(() => {
    loadAccounts()
  }, [])

  const loadAccounts = async () => {
    try {
      const data = await getAccounts()
      setAccounts(data)
    } catch (error) {
      console.error('Failed to load accounts:', error)
    }
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      if (editing) {
        const updated = await updateAccount(editing.id, { ...formData })
        setAccounts(accounts.map((a) => (a.id === editing.id ? updated : a)))
      } else {
        const newAccount = await createAccount({ ...formData })
        setAccounts([...accounts, newAccount])
      }
      setOpen(false)
      setEditing(null)
      setFormData({ code: '', name: '', account_type: 'Asset' })
    } catch (error) {
      console.error('Failed to save account:', error)
    }
  }

  const handleEdit = (account: Account) => {
    setEditing(account)
    setFormData({ code: account.code, name: account.name, account_type: account.account_type })
    setOpen(true)
  }

  const handleDelete = async (id: string) => {
    if (confirm(t(language, 'accounts.deleteConfirm'))) {
      try {
        await deleteAccount(id)
        setAccounts(accounts.filter(a => a.id !== id))
      } catch (error) {
        console.error('Failed to delete account:', error)
      }
    }
  }

  const filteredAccounts = accounts.filter(a =>
    (a.name.toLowerCase().includes(search.toLowerCase()) ||
      a.code.toLowerCase().includes(search.toLowerCase())) &&
    (!typeFilter || a.account_type === typeFilter)
  )

  const typeIcons = {
    Asset: CreditCard,
    Liability: Building,
    Equity: Landmark,
    Revenue: TrendingUp,
    Expense: Minus,
  }

  const typeOptions = ACCOUNT_TYPES.map((type) => ({
    value: type,
    label: accountTypeLabel(language, type),
  }))

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.accountsT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.accountsS')}</p>
        </div>
        <Button onClick={() => { setEditing(null); setFormData({ code: '', name: '', account_type: 'Asset' }); setOpen(true); }}>
          <Plus className="h-4 w-4 me-2" />
          {t(language, 'accounts.add')}
        </Button>
      </div>

      <Card>
        <CardContent className="pt-6">
          <div className="flex flex-col sm:flex-row gap-4 mb-6">
            <Input
              placeholder={t(language, 'accounts.searchPh')}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              className="max-w-sm"
            />
            <Select
              placeholder={t(language, 'accounts.filterType')}
              options={[{ value: '', label: t(language, 'accounts.allTypes') }, ...typeOptions]}
              value={typeFilter}
              onChange={(e) => setTypeFilter(e.target.value)}
              className="max-w-xs"
            />
          </div>

          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t(language, 'common.code')}</TableHead>
                <TableHead>{t(language, 'common.name')}</TableHead>
                <TableHead>{t(language, 'common.type')}</TableHead>
                <TableHead>{t(language, 'common.status')}</TableHead>
                <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {filteredAccounts.length > 0 ? (
                filteredAccounts.map((account) => {
                  const Icon = typeIcons[account.account_type] || CreditCard
                  return (
                    <TableRow key={account.id}>
                      <TableCell className="font-mono font-medium">{account.code}</TableCell>
                      <TableCell>{account.name}</TableCell>
                      <TableCell>
                        <Badge variant="secondary" className="gap-1">
                          <Icon className="h-3 w-3" />
                          {accountTypeLabel(language, account.account_type)}
                        </Badge>
                      </TableCell>
                      <TableCell>
                        <Badge variant={account.is_active ? 'success' : 'secondary'}>
                          {account.is_active ? t(language, 'common.active') : t(language, 'common.inactive')}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-end">
                        <div className="flex items-center justify-end gap-2">
                          <Button variant="ghost" size="icon" onClick={() => handleEdit(account)} aria-label={t(language, 'accounts.editAria')}>
                            <Edit className="h-4 w-4" />
                          </Button>
                          <Button variant="ghost" size="icon" onClick={() => handleDelete(account.id)} aria-label={t(language, 'accounts.deleteAria')}>
                            <Trash2 className="h-4 w-4 text-rose-500" />
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  )
                })
              ) : (
                <TableRow>
                  <TableCell colSpan={5} className="text-center text-muted-foreground py-8">
                    {t(language, 'accounts.noResults')}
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
            <DialogTitle>{editing ? t(language, 'accounts.editTitle') : t(language, 'accounts.newTitle')}</DialogTitle>
            <DialogDescription>
              {editing ? t(language, 'accounts.editDesc') : t(language, 'accounts.newDesc')}
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit}>
            <div className="grid gap-4 py-4">
              <Input
                label={t(language, 'common.code')}
                value={formData.code}
                onChange={(e) => setFormData({ ...formData, code: e.target.value.toUpperCase() })}
                placeholder={t(language, 'accounts.codePh')}
                required
              />
              <Input
                label={t(language, 'common.name')}
                value={formData.name}
                onChange={(e) => setFormData({ ...formData, name: e.target.value })}
                placeholder={t(language, 'accounts.namePh')}
                required
              />
              <Select
                label={t(language, 'accounts.typeLabel')}
                value={formData.account_type}
                onChange={(e) => setFormData({ ...formData, account_type: e.target.value as Account['account_type'] })}
                options={typeOptions}
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{editing ? t(language, 'common.update') : t(language, 'common.create')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
