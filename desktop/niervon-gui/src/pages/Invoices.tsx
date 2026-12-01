'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, DollarSign, Trash2 } from 'lucide-react'
import { formatMoney, formatDate, parseMoney } from '@/utils/helpers'
import { getInvoices, createInvoice, deleteInvoice, recordInvoicePayment, Invoice } from '@/api'
import { getAccounts, getCustomers, createCustomer, Account, Customer } from '@/api'
import {
  getInvoiceTemplates, createInvoiceTemplate, deleteInvoiceTemplate, generateInvoices, InvoiceTemplate,
} from '@/api'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { useStore } from '@/store'
import { t, tf, frequencyLabel, statusLabel } from '@/i18n/dict'

const FREQUENCIES: InvoiceTemplate['frequency'][] = ['Weekly', 'Monthly', 'Yearly']
const today = () => new Date().toISOString().split('T')[0]
const inDays = (days: number) => new Date(Date.now() + days * 24 * 60 * 60 * 1000).toISOString().split('T')[0]

export function Invoices() {
  const { currency, language } = useStore()
  const [invoices, setInvoices] = React.useState<Invoice[]>([])
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [customers, setCustomers] = React.useState<Customer[]>([])
  const [open, setOpen] = React.useState(false)
  const [paymentOpen, setPaymentOpen] = React.useState<Invoice | null>(null)
  const [formData, setFormData] = React.useState({
    customer_id: '',
    amount: '',
    date: today(),
    due_date: inDays(30),
    receivable_account: '',
  })
  const [paymentForm, setPaymentForm] = React.useState({ amount: '', date: today(), account_id: '' })
  const [templates, setTemplates] = React.useState<InvoiceTemplate[]>([])
  const [templateOpen, setTemplateOpen] = React.useState(false)
  const [templateForm, setTemplateForm] = React.useState({
    customer_id: '',
    amount: '',
    receivable_account: '',
    frequency: 'Monthly' as InvoiceTemplate['frequency'],
    start_date: today(),
    end_date: '',
  })
  const [customerOpen, setCustomerOpen] = React.useState(false)
  const [customerForm, setCustomerForm] = React.useState({ name: '', email: '', phone: '' })

  React.useEffect(() => {
    loadData()
  }, [])

  const loadData = async () => {
    try {
      const [inv, acc, cust, tmpl] = await Promise.all([getInvoices(), getAccounts(), getCustomers(), getInvoiceTemplates()])
      setInvoices(inv)
      setAccounts(acc)
      setCustomers(cust)
      setTemplates(tmpl)
    } catch (error) {
      console.error('Failed to load invoices:', error)
    }
  }

  const customerName = (id: string) =>
    customers.find((c) => c.id === id)?.name ?? id.slice(0, 8)

  const assetOptions = accounts
    .filter(a => a.account_type === 'Asset')
    .map(a => ({ value: a.id, label: `${a.code} · ${a.name}` }))

  const customerOptions = customers.map(c => ({ value: c.id, label: c.name }))

  const handleCustomerSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const customer = await createCustomer({
        id: crypto.randomUUID(),
        name: customerForm.name,
        email: customerForm.email || null,
        phone: customerForm.phone || null,
      })
      setCustomers([...customers, customer])
      setFormData({ ...formData, customer_id: customer.id })
      setCustomerOpen(false)
      setCustomerForm({ name: '', email: '', phone: '' })
    } catch (error) {
      console.error('Failed to create customer:', error)
    }
  }

  const handleTemplateSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const template = await createInvoiceTemplate({
        id: crypto.randomUUID(),
        customer_id: templateForm.customer_id,
        amount_minor_units: parseMoney(templateForm.amount),
        currency,
        receivable_account_id: templateForm.receivable_account,
        frequency: templateForm.frequency,
        start_date: templateForm.start_date,
        end_date: templateForm.end_date || null,
      })
      setTemplates([...templates, template])
      setTemplateOpen(false)
      setTemplateForm({
        customer_id: '',
        amount: '',
        receivable_account: '',
        frequency: 'Monthly',
        start_date: today(),
        end_date: '',
      })
    } catch (error) {
      console.error('Failed to create template:', error)
    }
  }

  const handleGenerate = async (id: string) => {
    try {
      const ids = await generateInvoices(id, today())
      if (ids.length > 0) {
        const inv = await getInvoices()
        setInvoices(inv)
      }
    } catch (error) {
      console.error('Failed to generate invoices:', error)
    }
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const invoice = await createInvoice({
        id: crypto.randomUUID(),
        customer_id: formData.customer_id,
        amount_minor_units: parseMoney(formData.amount),
        currency,
        issue_date: formData.date,
        due_date: formData.due_date || null,
        receivable_account_id: formData.receivable_account,
      })
      setInvoices([...invoices, invoice])
      setOpen(false)
      resetForm()
    } catch (error) {
      console.error('Failed to create invoice:', error)
    }
  }

  const handlePayment = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!paymentOpen) return
    try {
      await recordInvoicePayment(paymentOpen.id, {
        payment_id: crypto.randomUUID(),
        date: paymentForm.date,
        amount_minor_units: parseMoney(paymentForm.amount),
        currency,
        cash_account_id: paymentForm.account_id,
      })
      setInvoices(invoices.map(inv => inv.id === paymentOpen.id ? { ...inv, amount_paid: { minor_units: inv.amount_paid.minor_units + parseMoney(paymentForm.amount), currency: inv.amount_paid.currency } } : inv))
      setPaymentOpen(null)
      setPaymentForm({ amount: '', date: today(), account_id: '' })
    } catch (error) {
      console.error('Failed to record payment:', error)
    }
  }

  const handleDelete = async (id: string) => {
    if (confirm(t(language, 'invoices.deleteConfirm'))) {
      try {
        await deleteInvoice(id)
        setInvoices(invoices.filter((inv) => inv.id !== id))
      } catch (error) {
        console.error('Failed to delete invoice:', error)
      }
    }
  }

  const invoiceStatus = (invoice: Invoice): 'Paid' | 'Partial' | 'Draft' => {
    if (invoice.amount_paid.minor_units >= invoice.amount.minor_units) return 'Paid'
    if (invoice.amount_paid.minor_units > 0) return 'Partial'
    return 'Draft'
  }

  const resetForm = () => {
    setFormData({
      customer_id: '',
      amount: '',
      date: today(),
      due_date: inDays(30),
      receivable_account: '',
    })
  }

  const getStatusVariant = (status: string) => {
    switch (status) {
      case 'Paid': return 'success'
      case 'Partial': return 'warning'
      case 'Overdue': return 'destructive'
      case 'Sent': return 'info'
      default: return 'secondary'
    }
  }

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.invT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.invS')}</p>
        </div>
        <Button onClick={() => { resetForm(); setOpen(true); }}>
          <Plus className="h-4 w-4 me-2" />
          {t(language, 'invoices.new')}
        </Button>
      </div>

      <Tabs defaultValue="invoices">
        <TabList>
          <TabTrigger value="invoices">{tf(language, 'invoices.tabInvoices', { n: invoices.length })}</TabTrigger>
          <TabTrigger value="templates">{tf(language, 'invoices.tabTemplates', { n: templates.length })}</TabTrigger>
        </TabList>

        <TabContent value="invoices">
          <Card>
            <CardContent className="pt-6">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t(language, 'invoices.colNumber')}</TableHead>
                    <TableHead>{t(language, 'invoices.colCustomer')}</TableHead>
                    <TableHead>{t(language, 'invoices.colDate')}</TableHead>
                    <TableHead>{t(language, 'invoices.colDue')}</TableHead>
                    <TableHead>{t(language, 'invoices.colAmount')}</TableHead>
                    <TableHead>{t(language, 'invoices.colPaid')}</TableHead>
                    <TableHead>{t(language, 'invoices.colBalance')}</TableHead>
                    <TableHead>{t(language, 'invoices.colStatus')}</TableHead>
                    <TableHead className="text-end">{t(language, 'invoices.colActions')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {invoices.length > 0 ? (
                    invoices.map((invoice) => {
                      const balance = invoice.amount.minor_units - invoice.amount_paid.minor_units
                      const status = invoiceStatus(invoice)
                      return (
                        <TableRow key={invoice.id}>
                          <TableCell className="font-mono font-medium">{invoice.id.slice(0, 8)}</TableCell>
                          <TableCell>{customerName(invoice.customer_id)}</TableCell>
                          <TableCell>{formatDate(invoice.issue_date)}</TableCell>
                          <TableCell>{invoice.due_date ? formatDate(invoice.due_date) : '-'}</TableCell>
                          <TableCell>{formatMoney(invoice.amount.minor_units, invoice.amount.currency)}</TableCell>
                          <TableCell>{formatMoney(invoice.amount_paid.minor_units, invoice.amount_paid.currency)}</TableCell>
                          <TableCell className={balance > 0 ? 'text-rose-500' : 'text-emerald-500'}><span className="font-mono">{formatMoney(balance, currency)}</span></TableCell>
                          <TableCell>
                            <Badge variant={getStatusVariant(status)}>{statusLabel(language, status)}</Badge>
                          </TableCell>
                          <TableCell className="text-end">
                            <div className="flex items-center justify-end gap-2">
                              {status !== 'Paid' && (
                                <Button variant="ghost" size="icon" onClick={() => setPaymentOpen(invoice)} aria-label={t(language, 'invoices.recordPaymentAria')}>
                                  <DollarSign className="h-4 w-4" />
                                </Button>
                              )}
                              <Button variant="ghost" size="icon" onClick={() => handleDelete(invoice.id)} aria-label={t(language, 'invoices.deleteAria')}>
                                <Trash2 className="h-4 w-4 text-rose-500" />
                              </Button>
                            </div>
                          </TableCell>
                        </TableRow>
                      )
                    })
                  ) : (
                    <TableRow>
                      <TableCell colSpan={9} className="text-center text-muted-foreground py-8">
                        {t(language, 'invoices.noResults')}
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="templates">
          <Card>
            <CardHeader className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
              <div>
                <CardTitle>{t(language, 'invoices.templatesTitle')}</CardTitle>
                <CardDescription>{t(language, 'invoices.templatesDesc')}</CardDescription>
              </div>
              <Button onClick={() => setTemplateOpen(true)}>
                <Plus className="h-4 w-4 me-2" /> {t(language, 'invoices.newTemplate')}
              </Button>
            </CardHeader>
            <CardContent>
              {templates.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'invoices.colCustomer')}</TableHead>
                      <TableHead>{t(language, 'invoices.colAmount')}</TableHead>
                      <TableHead>{t(language, 'common.frequency')}</TableHead>
                      <TableHead>{t(language, 'invoices.colStart')}</TableHead>
                      <TableHead className="text-end">{t(language, 'invoices.colActions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {templates.map((template) => (
                      <TableRow key={template.id}>
                        <TableCell className="font-medium">{customerName(template.customer_id)}</TableCell>
                        <TableCell className="font-mono">{formatMoney(template.amount.minor_units, template.amount.currency)}</TableCell>
                        <TableCell><Badge variant="secondary">{frequencyLabel(language, template.frequency)}</Badge></TableCell>
                        <TableCell>{formatDate(template.start_date)}</TableCell>
                        <TableCell className="text-end">
                          <div className="flex items-center justify-end gap-2">
                            <Button variant="outline" size="sm" onClick={() => handleGenerate(template.id)}>{t(language, 'invoices.generateDue')}</Button>
                            <Button
                              variant="ghost" size="icon" aria-label={t(language, 'invoices.deleteTemplateAria')}
                              onClick={async () => {
                                if (!confirm(t(language, 'invoices.deleteTemplateConfirm'))) return
                                try {
                                  await deleteInvoiceTemplate(template.id)
                                  setTemplates(templates.filter((x) => x.id !== template.id))
                                } catch (error) {
                                  console.error('Failed to delete template:', error)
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
                <p className="text-center text-muted-foreground py-8">{t(language, 'invoices.noTemplates')}</p>
              )}
            </CardContent>
          </Card>
        </TabContent>
      </Tabs>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'invoices.newTitle')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleSubmit}>
            <div className="grid gap-4 py-4">
              <div className="flex items-end gap-2">
                <div className="flex-1">
                  <Select
                    label={t(language, 'invoices.colCustomer')}
                    value={formData.customer_id}
                    onChange={(e) => setFormData({ ...formData, customer_id: e.target.value })}
                    options={customerOptions}
                    placeholder={t(language, 'invoices.selectCustomer')}
                    required
                  />
                </div>
                <Button type="button" variant="outline" onClick={() => setCustomerOpen(true)}>
                  <Plus className="h-4 w-4 me-1" /> {t(language, 'common.new')}
                </Button>
              </div>
              <Input
                label={t(language, 'common.amount')}
                type="number"
                step="0.01"
                value={formData.amount}
                onChange={(e) => setFormData({ ...formData, amount: e.target.value })}
                placeholder={t(language, 'invoices.amountPh')}
                required
              />
              <div className="grid grid-cols-2 gap-4">
                <Input
                  label={t(language, 'invoices.invoiceDate')}
                  type="date"
                  value={formData.date}
                  onChange={(e) => setFormData({ ...formData, date: e.target.value })}
                  required
                />
                <Input
                  label={t(language, 'common.dueDate')}
                  type="date"
                  value={formData.due_date}
                  onChange={(e) => setFormData({ ...formData, due_date: e.target.value })}
                  required
                />
              </div>
              <Select
                label={t(language, 'invoices.receivable')}
                value={formData.receivable_account}
                onChange={(e) => setFormData({ ...formData, receivable_account: e.target.value })}
                options={assetOptions}
                placeholder={t(language, 'transactions.selectAccount')}
                required
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{t(language, 'invoices.createInvoice')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={customerOpen} onOpenChange={setCustomerOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'invoices.newCustomer')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleCustomerSubmit}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'common.name')} value={customerForm.name} onChange={(e) => setCustomerForm({ ...customerForm, name: e.target.value })} required />
              <Input label={t(language, 'common.email')} type="email" value={customerForm.email} onChange={(e) => setCustomerForm({ ...customerForm, email: e.target.value })} />
              <Input label={t(language, 'common.phone')} value={customerForm.phone} onChange={(e) => setCustomerForm({ ...customerForm, phone: e.target.value })} />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setCustomerOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'invoices.createCustomer')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={templateOpen} onOpenChange={setTemplateOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'invoices.newTemplateTitle')}</DialogTitle>
            <DialogDescription>{t(language, 'invoices.newTemplateDesc')}</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleTemplateSubmit}>
            <div className="grid gap-4 py-4">
              <Select
                label={t(language, 'invoices.colCustomer')} value={templateForm.customer_id}
                onChange={(e) => setTemplateForm({ ...templateForm, customer_id: e.target.value })}
                options={customerOptions}
                placeholder={t(language, 'invoices.selectCustomer')} required
              />
              <Input label={t(language, 'common.amount')} type="number" step="0.01" value={templateForm.amount} onChange={(e) => setTemplateForm({ ...templateForm, amount: e.target.value })} required />
              <Select
                label={t(language, 'invoices.receivable')} value={templateForm.receivable_account}
                onChange={(e) => setTemplateForm({ ...templateForm, receivable_account: e.target.value })}
                options={assetOptions}
                placeholder={t(language, 'transactions.selectAccount')} required
              />
              <Select
                label={t(language, 'common.frequency')} value={templateForm.frequency}
                onChange={(e) => setTemplateForm({ ...templateForm, frequency: e.target.value as InvoiceTemplate['frequency'] })}
                options={FREQUENCIES.map(f => ({ value: f, label: frequencyLabel(language, f) }))}
              />
              <div className="grid grid-cols-2 gap-4">
                <Input label={t(language, 'common.startDate')} type="date" value={templateForm.start_date} onChange={(e) => setTemplateForm({ ...templateForm, start_date: e.target.value })} required />
                <Input label={t(language, 'recurring.endOptional')} type="date" value={templateForm.end_date} onChange={(e) => setTemplateForm({ ...templateForm, end_date: e.target.value })} />
              </div>
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setTemplateOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit">{t(language, 'invoices.createTemplate')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={!!paymentOpen} onOpenChange={(open) => !open && setPaymentOpen(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'invoices.recordPayment')}</DialogTitle>
            <DialogDescription>
              {paymentOpen ? tf(language, 'invoices.invoiceRef', { id: paymentOpen.id.slice(0, 8) }) : ''}
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handlePayment}>
            <div className="grid gap-4 py-4">
              <Input
                label={t(language, 'invoices.paymentAmount')}
                type="number"
                step="0.01"
                value={paymentForm.amount}
                onChange={(e) => setPaymentForm({ ...paymentForm, amount: e.target.value })}
                placeholder="500.00"
                required
              />
              <Input
                label={t(language, 'common.date')}
                type="date"
                value={paymentForm.date}
                onChange={(e) => setPaymentForm({ ...paymentForm, date: e.target.value })}
                required
              />
              <Select
                label={t(language, 'invoices.paymentAccount')}
                value={paymentForm.account_id}
                onChange={(e) => setPaymentForm({ ...paymentForm, account_id: e.target.value })}
                options={assetOptions}
                placeholder={t(language, 'transactions.selectAccount')}
                required
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setPaymentOpen(null)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{t(language, 'invoices.recordPayment')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
