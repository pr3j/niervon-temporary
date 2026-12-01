'use client'
import * as React from 'react'
import { Card, CardContent } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, DollarSign, Trash2, Building } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import {
  getVendors, createVendor, deleteVendor, getBills, createBill, deleteBill, payBill,
  getAccounts, Vendor, Bill, Account,
} from '@/api'
import { useStore } from '@/store'
import { t, tf, statusLabel } from '@/i18n/dict'

function billStatus(b: Bill): 'Paid' | 'Partial' | 'Draft' {
  if (b.amount_paid.minor_units >= b.amount.minor_units) return 'Paid'
  if (b.amount_paid.minor_units > 0) return 'Partial'
  return 'Draft'
}

export function Bills() {
  const { currency, language } = useStore()
  const [vendors, setVendors] = React.useState<Vendor[]>([])
  const [bills, setBills] = React.useState<Bill[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [vendorOpen, setVendorOpen] = React.useState(false)
  const [billOpen, setBillOpen] = React.useState(false)
  const [payOpen, setPayOpen] = React.useState<Bill | null>(null)
  const [vendorForm, setVendorForm] = React.useState({ name: '', email: '', phone: '', address: '' })
  const [billForm, setBillForm] = React.useState({
    vendor_id: '',
    amount: '',
    issue_date: new Date().toISOString().split('T')[0],
    due_date: '',
    payable_account_id: '',
  })
  const [payForm, setPayForm] = React.useState({ amount: '', date: new Date().toISOString().split('T')[0], cash_account_id: '' })

  React.useEffect(() => {
    Promise.all([getVendors(), getBills(), getAccounts()])
      .then(([v, b, a]) => {
        setVendors(v)
        setBills(b)
        setAccounts(a)
      })
      .catch((e) => console.error('Failed to load bills data:', e))
  }, [])

  const handleVendorSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const vendor = await createVendor({
        id: crypto.randomUUID(),
        name: vendorForm.name,
        email: vendorForm.email || null,
        phone: vendorForm.phone || null,
        address: vendorForm.address || null,
      })
      setVendors([...vendors, vendor])
      setVendorOpen(false)
      setVendorForm({ name: '', email: '', phone: '', address: '' })
    } catch (error) {
      console.error('Failed to create vendor:', error)
    }
  }

  const handleBillSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const bill = await createBill({
        id: crypto.randomUUID(),
        vendor_id: billForm.vendor_id,
        amount_minor_units: parseMoney(billForm.amount),
        currency,
        issue_date: billForm.issue_date,
        payable_account_id: billForm.payable_account_id,
        due_date: billForm.due_date || null,
      })
      setBills([...bills, bill])
      setBillOpen(false)
      setBillForm({ vendor_id: '', amount: '', issue_date: new Date().toISOString().split('T')[0], due_date: '', payable_account_id: '' })
    } catch (error) {
      console.error('Failed to create bill:', error)
    }
  }

  const handlePay = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!payOpen) return
    try {
      await payBill(payOpen.id, {
        payment_id: crypto.randomUUID(),
        date: payForm.date,
        amount_minor_units: parseMoney(payForm.amount),
        currency,
        cash_account_id: payForm.cash_account_id,
      })
      const paid = parseMoney(payForm.amount)
      setBills(bills.map((b) => (b.id === payOpen.id ? { ...b, amount_paid: { minor_units: b.amount_paid.minor_units + paid, currency: b.amount_paid.currency } } : b)))
      setPayOpen(null)
      setPayForm({ amount: '', date: new Date().toISOString().split('T')[0], cash_account_id: '' })
    } catch (error) {
      console.error('Failed to pay bill:', error)
    }
  }

  const assetAccounts = accounts.filter((a) => a.account_type === 'Asset')
  const liabilityAccounts = accounts.filter((a) => a.account_type === 'Liability')
  const vendorName = (id: string) => vendors.find((v) => v.id === id)?.name ?? id.slice(0, 8)

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.billsT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.billsS')}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" onClick={() => setVendorOpen(true)}>
            <Plus className="h-4 w-4 me-2" /> {t(language, 'bills.newVendor')}
          </Button>
          <Button onClick={() => setBillOpen(true)}>
            <Plus className="h-4 w-4 me-2" /> {t(language, 'bills.newBill')}
          </Button>
        </div>
      </div>

      <Tabs defaultValue="bills">
        <TabList>
          <TabTrigger value="bills">{tf(language, 'bills.tabBills', { n: bills.length })}</TabTrigger>
          <TabTrigger value="vendors">
            <Building className="h-4 w-4 me-2" /> {tf(language, 'bills.tabVendors', { n: vendors.length })}
          </TabTrigger>
        </TabList>

        <TabContent value="bills">
          <Card>
            <CardContent className="pt-6">
              {bills.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'bills.colVendor')}</TableHead>
                      <TableHead>{t(language, 'bills.colIssue')}</TableHead>
                      <TableHead>{t(language, 'bills.colDue')}</TableHead>
                      <TableHead>{t(language, 'common.amount')}</TableHead>
                      <TableHead>{t(language, 'common.paid')}</TableHead>
                      <TableHead>{t(language, 'common.balance')}</TableHead>
                      <TableHead>{t(language, 'common.status')}</TableHead>
                      <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {bills.map((b) => {
                      const balance = b.amount.minor_units - b.amount_paid.minor_units
                      const status = billStatus(b)
                      return (
                        <TableRow key={b.id}>
                          <TableCell className="font-medium">{vendorName(b.vendor_id)}</TableCell>
                          <TableCell>{formatDate(b.issue_date)}</TableCell>
                          <TableCell>{b.due_date ? formatDate(b.due_date) : '-'}</TableCell>
                          <TableCell>{formatMoney(b.amount.minor_units, b.amount.currency)}</TableCell>
                          <TableCell>{formatMoney(b.amount_paid.minor_units, b.amount_paid.currency)}</TableCell>
                          <TableCell className={balance > 0 ? 'text-rose-500 font-mono' : 'text-emerald-500 font-mono'}>
                            {formatMoney(balance, currency)}
                          </TableCell>
                          <TableCell>
                            <Badge variant={status === 'Paid' ? 'success' : status === 'Partial' ? 'warning' : 'secondary'}>{statusLabel(language, status)}</Badge>
                          </TableCell>
                          <TableCell className="text-end">
                            <div className="flex items-center justify-end gap-2">
                              {status !== 'Paid' && (
                                <Button variant="ghost" size="icon" onClick={() => setPayOpen(b)} aria-label={t(language, 'bills.payAria')}>
                                  <DollarSign className="h-4 w-4" />
                                </Button>
                              )}
                              <Button
                                variant="ghost" size="icon" aria-label={t(language, 'bills.deleteAria')}
                                onClick={async () => {
                                  if (!confirm(t(language, 'bills.deleteConfirm'))) return
                                  try {
                                    await deleteBill(b.id)
                                    setBills(bills.filter((x) => x.id !== b.id))
                                  } catch (error) {
                                    console.error('Failed to delete bill:', error)
                                  }
                                }}
                              >
                                <Trash2 className="h-4 w-4 text-rose-500" />
                              </Button>
                            </div>
                          </TableCell>
                        </TableRow>
                      )
                    })}
                  </TableBody>
                </Table>
              ) : (
                <p className="text-center text-muted-foreground py-8">{t(language, 'bills.noBills')}</p>
              )}
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="vendors">
          <Card>
            <CardContent className="pt-6">
              {vendors.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'common.name')}</TableHead>
                      <TableHead>{t(language, 'common.email')}</TableHead>
                      <TableHead>{t(language, 'common.phone')}</TableHead>
                      <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {vendors.map((v) => (
                      <TableRow key={v.id}>
                        <TableCell className="font-medium">{v.name}</TableCell>
                        <TableCell>{v.email ?? '-'}</TableCell>
                        <TableCell>{v.phone ?? '-'}</TableCell>
                        <TableCell className="text-end">
                          <Button
                            variant="ghost" size="icon" aria-label={t(language, 'bills.deleteVendorAria')}
                            onClick={async () => {
                              if (!confirm(t(language, 'bills.deleteVendorConfirm'))) return
                              try {
                                await deleteVendor(v.id)
                                setVendors(vendors.filter((x) => x.id !== v.id))
                              } catch (error) {
                                console.error('Failed to delete vendor:', error)
                              }
                            }}
                          >
                            <Trash2 className="h-4 w-4 text-rose-500" />
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <p className="text-center text-muted-foreground py-8">{t(language, 'bills.noVendors')}</p>
              )}
            </CardContent>
          </Card>
        </TabContent>
      </Tabs>

      <Dialog open={vendorOpen} onOpenChange={setVendorOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'bills.newVendorTitle')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleVendorSubmit}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'common.name')} value={vendorForm.name} onChange={(e) => setVendorForm({ ...vendorForm, name: e.target.value })} placeholder={t(language, 'bills.namePh')} required />
              <Input label={t(language, 'common.email')} type="email" value={vendorForm.email} onChange={(e) => setVendorForm({ ...vendorForm, email: e.target.value })} placeholder={t(language, 'bills.emailPh')} />
              <Input label={t(language, 'common.phone')} value={vendorForm.phone} onChange={(e) => setVendorForm({ ...vendorForm, phone: e.target.value })} />
              <Input label={t(language, 'common.address')} value={vendorForm.address} onChange={(e) => setVendorForm({ ...vendorForm, address: e.target.value })} />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setVendorOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'bills.createVendor')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={billOpen} onOpenChange={setBillOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'bills.newBillTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'bills.billDesc')}</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleBillSubmit}>
            <div className="grid gap-4 py-4">
              <Select
                label={t(language, 'bills.colVendor')} value={billForm.vendor_id}
                onChange={(e) => setBillForm({ ...billForm, vendor_id: e.target.value })}
                options={vendors.map((v) => ({ value: v.id, label: v.name }))}
                placeholder={t(language, 'bills.selectVendor')} required
              />
              <Input label={t(language, 'common.amount')} type="number" step="0.01" value={billForm.amount} onChange={(e) => setBillForm({ ...billForm, amount: e.target.value })} placeholder="850.00" required />
              <div className="grid grid-cols-2 gap-4">
                <Input label={t(language, 'common.issueDate')} type="date" value={billForm.issue_date} onChange={(e) => setBillForm({ ...billForm, issue_date: e.target.value })} required />
                <Input label={t(language, 'common.dueDate')} type="date" value={billForm.due_date} onChange={(e) => setBillForm({ ...billForm, due_date: e.target.value })} />
              </div>
              <Select
                label={t(language, 'bills.payable')} value={billForm.payable_account_id}
                onChange={(e) => setBillForm({ ...billForm, payable_account_id: e.target.value })}
                options={liabilityAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'bills.selectLiability')} required
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setBillOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'bills.createBill')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={!!payOpen} onOpenChange={(o) => !o && setPayOpen(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'bills.payTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'bills.payDesc')}</DialogDescription>
          </DialogHeader>
          <form onSubmit={handlePay}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'common.amount')} type="number" step="0.01" value={payForm.amount} onChange={(e) => setPayForm({ ...payForm, amount: e.target.value })} required />
              <Input label={t(language, 'common.date')} type="date" value={payForm.date} onChange={(e) => setPayForm({ ...payForm, date: e.target.value })} required />
              <Select
                label={t(language, 'bills.cashAccount')} value={payForm.cash_account_id}
                onChange={(e) => setPayForm({ ...payForm, cash_account_id: e.target.value })}
                options={assetAccounts.map((a) => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
                placeholder={t(language, 'transactions.selectAccount')} required
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setPayOpen(null)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'invoices.recordPayment')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
