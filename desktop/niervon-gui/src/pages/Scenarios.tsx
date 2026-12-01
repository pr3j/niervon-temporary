'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/Dialog'
import { Plus, Brain, Zap, Trash2, Calculator } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import { runScenario, getAccounts, Account } from '@/api'
import { useStore } from '@/store'
import { t, tf } from '@/i18n/dict'

export function Scenarios() {
  const { currency, language } = useStore()
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [scenarios, setScenarios] = React.useState<any[]>([])
  const [open, setOpen] = React.useState(false)
  const [formData, setFormData] = React.useState({
    name: '',
    transactions: [] as any[],
  })
  const [newTx, setNewTx] = React.useState({
    date: new Date().toISOString().split('T')[0],
    description: '',
    amount: '',
    account_id: '',
    category_account_id: '',
  })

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

  const accountName = (id: string) => accounts.find(a => a.id === id)?.name ?? id.slice(0, 8)

  const addTransaction = () => {
    if (!newTx.description || !newTx.amount || !newTx.account_id || !newTx.category_account_id) return
    setFormData(prev => ({
      ...prev,
      transactions: [...prev.transactions, { ...newTx, id: Date.now().toString() }],
    }))
    setNewTx({ ...newTx, description: '', amount: '' })
  }

  const removeTransaction = (id: string) => {
    setFormData(prev => ({
      ...prev,
      transactions: prev.transactions.filter((tx: any) => tx.id !== id),
    }))
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const result = await runScenario(formData.name, formData.transactions.map((tx: any) => ({
        date: tx.date,
        description: tx.description,
        amount_minor_units: parseMoney(tx.amount),
        currency,
        account_id: tx.account_id,
        category_account_id: tx.category_account_id,
      })))
      setScenarios([{ ...formData, result, createdAt: new Date().toISOString() }, ...scenarios])
      setOpen(false)
      resetForm()
    } catch (error) {
      console.error('Scenario failed:', error)
    }
  }

  const resetForm = () => {
    setFormData({ name: '', transactions: [] })
    setNewTx({ date: new Date().toISOString().split('T')[0], description: '', amount: '', account_id: '', category_account_id: '' })
  }

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.scenT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.scenS')}</p>
        </div>
        <Button onClick={() => { resetForm(); setOpen(true); }}>
          <Plus className="h-4 w-4 me-2" />
          {t(language, 'scenarios.new')}
        </Button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        <Card className="lg:col-span-2">
          <CardHeader>
            <CardTitle>{t(language, 'scenarios.createTitle')}</CardTitle>
            <CardDescription>{t(language, 'scenarios.createDesc')}</CardDescription>
          </CardHeader>
          <CardContent>
            <form onSubmit={handleSubmit}>
              <div className="grid gap-4 mb-6">
                <Input
                  label={t(language, 'scenarios.nameLabel')}
                  value={formData.name}
                  onChange={(e) => setFormData({ ...formData, name: e.target.value })}
                  placeholder={t(language, 'scenarios.namePh')}
                  required
                />
              </div>

              <div className="space-y-4 mb-6">
                <div className="flex items-center justify-between mb-2">
                  <h4 className="font-medium">{t(language, 'scenarios.transactions')}</h4>
                  <Button type="button" variant="outline" size="sm" onClick={addTransaction} disabled={!newTx.description || !newTx.amount}>
                    <Plus className="h-4 w-4 me-1" />
                    {t(language, 'common.add')}
                  </Button>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-3 xl:grid-cols-6 gap-2">
                  <Input
                    type="date"
                    value={newTx.date}
                    onChange={(e) => setNewTx({ ...newTx, date: e.target.value })}
                    className="sm:col-span-1"
                  />
                  <Input
                    placeholder={t(language, 'scenarios.descPh')}
                    value={newTx.description}
                    onChange={(e) => setNewTx({ ...newTx, description: e.target.value })}
                    className="sm:col-span-2"
                  />
                  <Input
                    type="number"
                    step="0.01"
                    placeholder={t(language, 'scenarios.amountPh')}
                    value={newTx.amount}
                    onChange={(e) => setNewTx({ ...newTx, amount: e.target.value })}
                    className="sm:col-span-1"
                  />
                  <Select
                    value={newTx.account_id}
                    onChange={(e) => setNewTx({ ...newTx, account_id: e.target.value })}
                    options={accounts.map(a => ({ value: a.id, label: a.name }))}
                    placeholder={t(language, 'scenarios.accountPh')}
                    className="sm:col-span-1"
                  />
                  <Select
                    value={newTx.category_account_id}
                    onChange={(e) => setNewTx({ ...newTx, category_account_id: e.target.value })}
                    options={accounts.map(a => ({ value: a.id, label: a.name }))}
                    placeholder={t(language, 'scenarios.categoryPh')}
                    className="sm:col-span-1"
                  />
                </div>

                {formData.transactions.length > 0 && (
                  <div className="space-y-2">
                    {formData.transactions.map((tx: any) => (
                      <div key={tx.id} className="flex items-center gap-2 p-2 bg-muted/50 rounded-lg flex-wrap min-w-0">
                        <span className="text-sm text-muted-foreground shrink-0">{formatDate(tx.date)}</span>
                        <span className="flex-1 font-medium min-w-0 truncate">{tx.description}</span>
                        <span className="font-mono text-rose-500 shrink-0">{tx.amount}</span>
                        <span className="text-sm text-muted-foreground truncate">
                          {accountName(tx.account_id)} / {accountName(tx.category_account_id)}
                        </span>
                        <Button variant="ghost" size="icon" onClick={() => removeTransaction(tx.id)}>
                          <Trash2 className="h-4 w-4 text-rose-500" />
                        </Button>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="flex justify-end">
                <Button type="submit" variant="default" disabled={formData.transactions.length === 0}>
                  <Zap className="h-4 w-4 me-2" />
                  {t(language, 'scenarios.run')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t(language, 'scenarios.recent')}</CardTitle>
          </CardHeader>
          <CardContent className="space-y-4">
            {scenarios.length > 0 ? (
              scenarios.map((scenario) => (
                <div key={scenario.createdAt} className="p-4 rounded-lg bg-muted/50 border border-border/50">
                  <div className="flex items-start justify-between mb-2">
                    <h4 className="font-medium">{scenario.name}</h4>
                    <span className="text-emerald-500 font-medium">{t(language, 'scenarios.completed')}</span>
                  </div>
                  <div className="text-sm text-muted-foreground mb-2">
                    {tf(language, 'scenarios.txCount', { n: scenario.transactions.length })} • {formatDate(scenario.createdAt)}
                  </div>
                  {scenario.result && (
                    <div className="p-3 rounded-lg bg-primary/10">
                      <p className="text-sm text-muted-foreground">{t(language, 'scenarios.projectedBalance')}</p>
                      <p className="text-2xl font-bold text-primary">{formatMoney(scenario.result.checking_balance_minor_units ?? 0, scenario.result.currency ?? currency)}</p>
                    </div>
                  )}
                </div>
              ))
            ) : (
              <div className="text-center py-8 text-muted-foreground">
                <Brain className="h-12 w-12 mx-auto mb-3 opacity-50" />
                <p>{t(language, 'scenarios.none')}</p>
                <p className="text-sm">{t(language, 'scenarios.noneSub')}</p>
              </div>
            )}
          </CardContent>
        </Card>
      </div>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t(language, 'scenarios.newTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'scenarios.templateDesc')}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-4 py-4">
            <Button variant="outline" className="h-20 flex flex-col gap-2 justify-center" onClick={() => {
              setOpen(false)
              setFormData(prev => ({
                ...prev,
                name: t(language, 'scenarios.buyLaptop'),
                transactions: [{
                  id: Date.now().toString(),
                  description: t(language, 'scenarios.laptopTx'),
                  amount: '-1299.00',
                  account_id: '',
                  category_account_id: '',
                  date: new Date().toISOString().split('T')[0],
                }],
              }))
            }}>
              <Calculator className="h-6 w-6 mx-auto" />
              <span>{t(language, 'scenarios.buyLaptop')}</span>
            </Button>
            <Button variant="outline" className="h-20 flex flex-col gap-2 justify-center" onClick={() => {
              setOpen(false)
              setFormData(prev => ({ ...prev, name: t(language, 'scenarios.emergency'), transactions: [] }))
            }}>
              <Zap className="h-6 w-6 mx-auto" />
              <span>{t(language, 'scenarios.emergency')}</span>
            </Button>
            <Button variant="outline" className="h-20 flex flex-col gap-2 justify-center" onClick={() => {
              setOpen(false)
              setFormData(prev => ({ ...prev, name: t(language, 'scenarios.vacation'), transactions: [] }))
            }}>
              <Brain className="h-6 w-6 mx-auto" />
              <span>{t(language, 'scenarios.vacation')}</span>
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  )
}
