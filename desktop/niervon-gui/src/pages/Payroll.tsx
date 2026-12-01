'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter } from '@/components/ui/Dialog'
import { Plus, Trash2, Users, ScrollText } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import {
  getEmployees, createEmployee, deleteEmployee, runPayroll, getJournal,
  getAccounts, Employee, PayrollRun, JournalEntry, Account,
} from '@/api'
import { useStore } from '@/store'
import { t, tf } from '@/i18n/dict'

export function Payroll() {
  const { currency, language } = useStore()
  const [employees, setEmployees] = React.useState<Employee[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [journal, setJournal] = React.useState<JournalEntry[]>([])
  const [lastRun, setLastRun] = React.useState<PayrollRun | null>(null)
  const [empOpen, setEmpOpen] = React.useState(false)
  const [runOpen, setRunOpen] = React.useState<Employee | null>(null)
  const [empForm, setEmpForm] = React.useState({ name: '', position: '', salary: '', taxRate: '20' })
  const [runForm, setRunForm] = React.useState({
    date: new Date().toISOString().split('T')[0],
    salary_expense_account_id: '',
    cash_account_id: '',
    tax_payable_account_id: '',
  })

  const load = React.useCallback(async () => {
    try {
      const [e, a, j] = await Promise.all([getEmployees(), getAccounts(), getJournal()])
      setEmployees(e)
      setAccounts(a)
      setJournal(j)
    } catch (error) {
      console.error('Failed to load payroll data:', error)
    }
  }, [])

  React.useEffect(() => {
    load()
  }, [load])

  const handleEmpSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const emp = await createEmployee({
        id: crypto.randomUUID(),
        name: empForm.name,
        position: empForm.position || null,
        salary_minor_units: parseMoney(empForm.salary),
        currency,
        tax_rate_bps: Math.round(parseFloat(empForm.taxRate) * 100),
      })
      setEmployees([...employees, emp])
      setEmpOpen(false)
      setEmpForm({ name: '', position: '', salary: '', taxRate: '20' })
    } catch (error) {
      console.error('Failed to create employee:', error)
    }
  }

  const handleRun = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!runOpen) return
    try {
      const result = await runPayroll({
        employee_id: runOpen.id,
        date: runForm.date,
        salary_expense_account_id: runForm.salary_expense_account_id,
        cash_account_id: runForm.cash_account_id,
        tax_payable_account_id: runForm.tax_payable_account_id,
      })
      setLastRun(result)
      setRunOpen(null)
      load()
    } catch (error) {
      console.error('Payroll run failed:', error)
    }
  }

  const expenseAccounts = accounts.filter((a) => a.account_type === 'Expense')
  const assetAccounts = accounts.filter((a) => a.account_type === 'Asset')
  const liabilityAccounts = accounts.filter((a) => a.account_type === 'Liability')
  const payrollEntries = journal.filter((j) => j.description.toLowerCase().includes('payroll'))

  const accountName = (id: string) => accounts.find((a) => a.id === id)?.name ?? id.slice(0, 12)
  const sideLabel = (side: string) => {
    const key = `common.${side.toLowerCase()}`
    return side.toLowerCase() === 'debit' || side.toLowerCase() === 'credit' ? t(language, key) : side
  }

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.payrollT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.payrollS')}</p>
        </div>
        <Button onClick={() => setEmpOpen(true)}>
          <Plus className="h-4 w-4 me-2" /> {t(language, 'payroll.newEmployee')}
        </Button>
      </div>

      {lastRun && (
        <Card className="border-emerald-500/30">
          <CardContent className="pt-6">
            <div className="flex flex-wrap gap-6 items-center">
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'payroll.gross')}</p>
                <p className="text-xl font-bold font-mono">{formatMoney(lastRun.gross_minor_units, lastRun.currency)}</p>
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'payroll.tax')}</p>
                <p className="text-xl font-bold font-mono text-amber-500">{formatMoney(lastRun.tax_minor_units, lastRun.currency)}</p>
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'payroll.net')}</p>
                <p className="text-xl font-bold font-mono text-emerald-500">{formatMoney(lastRun.net_minor_units, lastRun.currency)}</p>
              </div>
              <Badge variant="success">{t(language, 'payroll.posted')}</Badge>
            </div>
          </CardContent>
        </Card>
      )}

      <Tabs defaultValue="employees">
        <TabList>
          <TabTrigger value="employees">
            <Users className="h-4 w-4 me-2" /> {tf(language, 'payroll.tabEmployees', { n: employees.length })}
          </TabTrigger>
          <TabTrigger value="history">
            <ScrollText className="h-4 w-4 me-2" /> {tf(language, 'payroll.tabJournal', { n: payrollEntries.length })}
          </TabTrigger>
        </TabList>

        <TabContent value="employees">
          <Card>
            <CardContent className="pt-6">
              {employees.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'common.name')}</TableHead>
                      <TableHead>{t(language, 'common.position')}</TableHead>
                      <TableHead>{t(language, 'common.salary')}</TableHead>
                      <TableHead>{t(language, 'payroll.colTaxRate')}</TableHead>
                      <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {employees.map((emp) => (
                      <TableRow key={emp.id}>
                        <TableCell className="font-medium">{emp.name}</TableCell>
                        <TableCell>{emp.position ?? '-'}</TableCell>
                        <TableCell className="font-mono">{formatMoney(emp.salary.minor_units, emp.salary.currency)}</TableCell>
                        <TableCell>{(emp.tax_rate_bps / 100).toFixed(2)}%</TableCell>
                        <TableCell className="text-end">
                          <div className="flex items-center justify-end gap-2">
                            <Button variant="outline" size="sm" onClick={() => setRunOpen(emp)}>{t(language, 'payroll.run')}</Button>
                            <Button
                              variant="ghost" size="icon" aria-label={t(language, 'payroll.deleteAria')}
                              onClick={async () => {
                                if (!confirm(t(language, 'payroll.deleteConfirm'))) return
                                try {
                                  await deleteEmployee(emp.id)
                                  setEmployees(employees.filter((x) => x.id !== emp.id))
                                } catch (error) {
                                  console.error('Failed to delete employee:', error)
                                }
                              }}
                            >
                              <Trash2 className="h-4 w-4 text-rose-500" />
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <p className="text-center text-muted-foreground py-8">{t(language, 'payroll.noEmployees')}</p>
              )}
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="history">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'payroll.journalTitle')}</CardTitle>
              <CardDescription>{t(language, 'payroll.journalDesc')}</CardDescription>
            </CardHeader>
            <CardContent>
              {payrollEntries.length > 0 ? (
                <div className="space-y-3">
                  {payrollEntries.map((j) => (
                    <div key={j.id} className="p-3 rounded-lg bg-muted/50">
                      <div className="flex items-center justify-between mb-2">
                        <p className="font-medium">{j.description}</p>
                        <span className="text-sm text-muted-foreground">{formatDate(j.date)}</span>
                      </div>
                      <div className="space-y-1">
                        {j.lines.map((l, i) => (
                          <div key={i} className="flex justify-between text-sm font-mono">
                            <span className="text-muted-foreground">{sideLabel(l.side)} · {accountName(l.account_id)}</span>
                            <span>{formatMoney(l.minor_units, l.currency)}</span>
                          </div>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="text-center text-muted-foreground py-8">{t(language, 'payroll.noRuns')}</p>
              )}
            </CardContent>
          </Card>
        </TabContent>
      </Tabs>

      <Dialog open={empOpen} onOpenChange={setEmpOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'payroll.newEmployeeTitle')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleEmpSubmit}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'common.name')} value={empForm.name} onChange={(e) => setEmpForm({ ...empForm, name: e.target.value })} required />
              <Input label={t(language, 'common.position')} value={empForm.position} onChange={(e) => setEmpForm({ ...empForm, position: e.target.value })} placeholder={t(language, 'payroll.positionPh')} />
              <Input label={t(language, 'payroll.salaryLabel')} type="number" step="0.01" value={empForm.salary} onChange={(e) => setEmpForm({ ...empForm, salary: e.target.value })} required />
              <Input label={t(language, 'payroll.taxRateLabel')} type="number" step="0.01" value={empForm.taxRate} onChange={(e) => setEmpForm({ ...empForm, taxRate: e.target.value })} required />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setEmpOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'payroll.createEmployee')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={!!runOpen} onOpenChange={(o) => !o && setRunOpen(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {runOpen ? `${t(language, 'payroll.runTitle')} · ${runOpen.name}` : t(language, 'payroll.runTitle')}
            </DialogTitle>
          </DialogHeader>
          <form onSubmit={handleRun}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'payroll.payDate')} type="date" value={runForm.date} onChange={(e) => setRunForm({ ...runForm, date: e.target.value })} required />
              <Select
                label={t(language, 'payroll.salaryExpense')} value={runForm.salary_expense_account_id}
                onChange={(e) => setRunForm({ ...runForm, salary_expense_account_id: e.target.value })}
                options={expenseAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'payroll.selectExpense')} required
              />
              <Select
                label={t(language, 'bills.cashAccount')} value={runForm.cash_account_id}
                onChange={(e) => setRunForm({ ...runForm, cash_account_id: e.target.value })}
                options={assetAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'payroll.selectCash')} required
              />
              <Select
                label={t(language, 'payroll.taxPayable')} value={runForm.tax_payable_account_id}
                onChange={(e) => setRunForm({ ...runForm, tax_payable_account_id: e.target.value })}
                options={liabilityAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'bills.selectLiability')} required
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setRunOpen(null)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'payroll.postPayroll')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
