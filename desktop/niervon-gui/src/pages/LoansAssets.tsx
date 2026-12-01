'use client'
import * as React from 'react'
import { Card, CardContent } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/Dialog'
import { Plus, Calculator, Trash2, BarChart2, Zap } from 'lucide-react'
import { formatMoney, parseMoney } from '@/utils/helpers'
import { getLoans, createLoan, deleteLoan, getLoanSchedule, getAssets, createAsset, deleteAsset, getAssetSchedule, Loan, Asset, LoanPayment, DepreciationEntry } from '@/api'
import { useStore } from '@/store'
import { t, tf } from '@/i18n/dict'

export function LoansAssets() {
  const { currency, language } = useStore()
  const [loans, setLoans] = React.useState<Loan[]>([])
  const [assets, setAssets] = React.useState<Asset[]>([])
  const [selectedLoan, setSelectedLoan] = React.useState<Loan | null>(null)
  const [selectedAsset, setSelectedAsset] = React.useState<Asset | null>(null)
  const [loanSchedule, setLoanSchedule] = React.useState<LoanPayment[]>([])
  const [assetSchedule, setAssetSchedule] = React.useState<DepreciationEntry[]>([])
  const [loanOpen, setLoanOpen] = React.useState(false)
  const [assetOpen, setAssetOpen] = React.useState(false)
  const [loanForm, setLoanForm] = React.useState({ principal: '', rate: '', term: '' })
  const [assetForm, setAssetForm] = React.useState({ name: '', purchase_cost: '', salvage_value: '', useful_life: '' })

  React.useEffect(() => {
    loadData()
  }, [])

  const loadData = async () => {
    try {
      const [l, a] = await Promise.all([getLoans(), getAssets()])
      setLoans(l)
      setAssets(a)
    } catch (error) {
      console.error('Failed to load loans/assets:', error)
    }
  }

  const handleLoanSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const loan = await createLoan({
        id: crypto.randomUUID(),
        principal_minor_units: parseMoney(loanForm.principal),
        currency,
        annual_interest_rate_bps: Math.round(parseFloat(loanForm.rate) * 100),
        term_months: parseInt(loanForm.term),
      })
      setLoans([...loans, loan])
      setLoanOpen(false)
      setLoanForm({ principal: '', rate: '', term: '' })
    } catch (error) {
      console.error('Failed to create loan:', error)
    }
  }

  const handleDeleteLoan = async (id: string) => {
    if (confirm(t(language, 'loans.deleteLoanConfirm'))) {
      try {
        await deleteLoan(id)
        setLoans(loans.filter((l) => l.id !== id))
      } catch (error) {
        console.error('Failed to delete loan:', error)
      }
    }
  }

  const handleDeleteAsset = async (id: string) => {
    if (confirm(t(language, 'loans.deleteAssetConfirm'))) {
      try {
        await deleteAsset(id)
        setAssets(assets.filter((a) => a.id !== id))
      } catch (error) {
        console.error('Failed to delete asset:', error)
      }
    }
  }

  const handleAssetSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    try {
      const asset = await createAsset({
        id: crypto.randomUUID(),
        name: assetForm.name,
        purchase_cost_minor_units: parseMoney(assetForm.purchase_cost),
        salvage_value_minor_units: parseMoney(assetForm.salvage_value),
        currency,
        useful_life_months: parseInt(assetForm.useful_life),
      })
      setAssets([...assets, asset])
      setAssetOpen(false)
      setAssetForm({ name: '', purchase_cost: '', salvage_value: '', useful_life: '' })
    } catch (error) {
      console.error('Failed to create asset:', error)
    }
  }

  const handleViewLoanSchedule = async (loan: Loan) => {
    try {
      const schedule = await getLoanSchedule(loan.id)
      setSelectedLoan(loan)
      setLoanSchedule(schedule)
    } catch (error) {
      console.error('Failed to load loan schedule:', error)
    }
  }

  const handleViewAssetSchedule = async (asset: Asset) => {
    try {
      const schedule = await getAssetSchedule(asset.id)
      setSelectedAsset(asset)
      setAssetSchedule(schedule)
    } catch (error) {
      console.error('Failed to load asset schedule:', error)
    }
  }

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.loansT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.loansS')}</p>
        </div>
        <div className="flex gap-2">
          <Button onClick={() => { setLoanForm({ principal: '', rate: '', term: '' }); setLoanOpen(true); }}>
            <Plus className="h-4 w-4 me-2" />
            {t(language, 'loans.addLoan')}
          </Button>
          <Button onClick={() => { setAssetForm({ name: '', purchase_cost: '', salvage_value: '', useful_life: '' }); setAssetOpen(true); }} variant="outline">
            <Plus className="h-4 w-4 me-2" />
            {t(language, 'loans.addAsset')}
          </Button>
        </div>
      </div>

      <Tabs defaultValue="loans">
        <TabList>
          <TabTrigger value="loans">
            <Calculator className="h-4 w-4 me-2" />
            {tf(language, 'loans.tabLoans', { n: loans.length })}
          </TabTrigger>
          <TabTrigger value="assets">
            <BarChart2 className="h-4 w-4 me-2" />
            {tf(language, 'loans.tabAssets', { n: assets.length })}
          </TabTrigger>
        </TabList>

        <TabContent value="loans">
          <Card>
            <CardContent className="pt-6">
              {loans.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'loans.colId')}</TableHead>
                      <TableHead>{t(language, 'loans.colPrincipal')}</TableHead>
                      <TableHead>{t(language, 'loans.colRate')}</TableHead>
                      <TableHead>{t(language, 'loans.colTerm')}</TableHead>
                      <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {loans.map((loan) => (
                      <TableRow key={loan.id}>
                        <TableCell className="font-mono text-xs">{loan.id.slice(0, 8)}</TableCell>
                        <TableCell>{formatMoney(loan.principal.minor_units, loan.principal.currency)}</TableCell>
                        <TableCell>{(loan.annual_interest_rate_bps / 100).toFixed(2)}%</TableCell>
                        <TableCell>{tf(language, 'loans.monthsCount', { n: loan.term_months })}</TableCell>
                        <TableCell className="text-end">
                          <div className="flex items-center justify-end gap-2">
                            <Button variant="ghost" size="icon" onClick={() => handleViewLoanSchedule(loan)} aria-label={t(language, 'loans.scheduleAria')}>
                              <Zap className="h-4 w-4" />
                            </Button>
                            <Button variant="ghost" size="icon" onClick={() => handleDeleteLoan(loan.id)} aria-label={t(language, 'common.delete')}>
                              <Trash2 className="h-4 w-4 text-rose-500" />
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <div className="text-center py-12 text-muted-foreground">
                  <Calculator className="h-12 w-12 mx-auto mb-3 opacity-50" />
                  <p>{t(language, 'loans.noneLoans')}</p>
                </div>
              )}
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="assets">
          <Card>
            <CardContent className="pt-6">
              {assets.length > 0 ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'common.name')}</TableHead>
                      <TableHead>{t(language, 'loans.colPurchase')}</TableHead>
                      <TableHead>{t(language, 'loans.colSalvage')}</TableHead>
                      <TableHead>{t(language, 'loans.colUsefulLife')}</TableHead>
                      <TableHead className="text-end">{t(language, 'common.actions')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {assets.map((asset) => (
                      <TableRow key={asset.id}>
                        <TableCell className="font-medium">{asset.name}</TableCell>
                        <TableCell>{formatMoney(asset.purchase_cost.minor_units, asset.purchase_cost.currency)}</TableCell>
                        <TableCell>{formatMoney(asset.salvage_value.minor_units, asset.salvage_value.currency)}</TableCell>
                        <TableCell>{tf(language, 'loans.monthsCount', { n: asset.useful_life_months })}</TableCell>
                        <TableCell className="text-end">
                          <div className="flex items-center justify-end gap-2">
                            <Button variant="ghost" size="icon" onClick={() => handleViewAssetSchedule(asset)} aria-label={t(language, 'loans.deprAria')}>
                              <BarChart2 className="h-4 w-4" />
                            </Button>
                            <Button variant="ghost" size="icon" onClick={() => handleDeleteAsset(asset.id)} aria-label={t(language, 'common.delete')}>
                              <Trash2 className="h-4 w-4 text-rose-500" />
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <div className="text-center py-12 text-muted-foreground">
                  <BarChart2 className="h-12 w-12 mx-auto mb-3 opacity-50" />
                  <p>{t(language, 'loans.noneAssets')}</p>
                </div>
              )}
            </CardContent>
          </Card>
        </TabContent>
      </Tabs>

      {selectedLoan && (
        <Dialog open={!!selectedLoan} onOpenChange={(open) => !open && setSelectedLoan(null)}>
          <DialogContent className="max-w-3xl max-h-[80vh]">
            <DialogHeader>
              <DialogTitle>{t(language, 'loans.amortTitle')}</DialogTitle>
              <DialogDescription>
                {tf(language, 'loans.amortDesc', {
                  total: formatMoney(selectedLoan.principal.minor_units, currency),
                  rate: (selectedLoan.annual_interest_rate_bps / 100).toFixed(2),
                  months: selectedLoan.term_months,
                })}
              </DialogDescription>
            </DialogHeader>
            <CardContent className="max-h-[60vh] overflow-y-auto">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t(language, 'loans.period')}</TableHead>
                    <TableHead>{t(language, 'loans.payment')}</TableHead>
                    <TableHead>{t(language, 'loans.colPrincipal')}</TableHead>
                    <TableHead>{t(language, 'loans.interest')}</TableHead>
                    <TableHead>{t(language, 'loans.remaining')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {loanSchedule.slice(0, 24).map((payment) => (
                    <TableRow key={payment.period}>
                      <TableCell>{payment.period}</TableCell>
                      <TableCell>{formatMoney(payment.payment_minor_units, payment.currency)}</TableCell>
                      <TableCell>{formatMoney(payment.principal_portion_minor_units, payment.currency)}</TableCell>
                      <TableCell>{formatMoney(payment.interest_portion_minor_units, payment.currency)}</TableCell>
                      <TableCell>{formatMoney(payment.remaining_balance_minor_units, payment.currency)}</TableCell>
                    </TableRow>
                  ))}
                  {loanSchedule.length > 24 && (
                    <TableRow>
                      <TableCell colSpan={5} className="text-center text-muted-foreground">
                        {tf(language, 'loans.morePeriods', { n: loanSchedule.length - 24 })}
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </CardContent>
          </DialogContent>
        </Dialog>
      )}

      {selectedAsset && (
        <Dialog open={!!selectedAsset} onOpenChange={(open) => !open && setSelectedAsset(null)}>
          <DialogContent className="max-w-3xl max-h-[80vh]">
            <DialogHeader>
              <DialogTitle>{tf(language, 'loans.deprTitle', { name: selectedAsset.name })}</DialogTitle>
              <DialogDescription>
                {tf(language, 'loans.deprDesc', {
                  cost: formatMoney(selectedAsset.purchase_cost.minor_units, currency),
                  salvage: formatMoney(selectedAsset.salvage_value.minor_units, currency),
                  months: selectedAsset.useful_life_months,
                })}
              </DialogDescription>
            </DialogHeader>
            <CardContent className="max-h-[60vh] overflow-y-auto">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t(language, 'loans.period')}</TableHead>
                    <TableHead>{t(language, 'loans.depreciation')}</TableHead>
                    <TableHead>{t(language, 'loans.accumulated')}</TableHead>
                    <TableHead>{t(language, 'loans.bookValue')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {assetSchedule.map((entry) => (
                    <TableRow key={entry.period}>
                      <TableCell>{entry.period}</TableCell>
                      <TableCell>{formatMoney(entry.depreciation_expense_minor_units, entry.currency)}</TableCell>
                      <TableCell>{formatMoney(entry.accumulated_depreciation_minor_units, entry.currency)}</TableCell>
                      <TableCell>{formatMoney(entry.book_value_minor_units, entry.currency)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </CardContent>
          </DialogContent>
        </Dialog>
      )}

      <Dialog open={loanOpen} onOpenChange={setLoanOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'loans.newLoan')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleLoanSubmit}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'loans.principalLabel')} type="number" step="0.01" value={loanForm.principal} onChange={(e) => setLoanForm({ ...loanForm, principal: e.target.value })} placeholder="12000.00" required />
              <Input label={t(language, 'loans.rateLabel')} type="number" step="0.01" value={loanForm.rate} onChange={(e) => setLoanForm({ ...loanForm, rate: e.target.value })} placeholder="6.5" required />
              <Input label={t(language, 'loans.termLabel')} type="number" value={loanForm.term} onChange={(e) => setLoanForm({ ...loanForm, term: e.target.value })} placeholder="24" required />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setLoanOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{t(language, 'loans.createLoan')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={assetOpen} onOpenChange={setAssetOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t(language, 'loans.newAsset')}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleAssetSubmit}>
            <div className="grid gap-4 py-4">
              <Input label={t(language, 'loans.assetName')} value={assetForm.name} onChange={(e) => setAssetForm({ ...assetForm, name: e.target.value })} placeholder={t(language, 'loans.assetNamePh')} required />
              <Input label={t(language, 'loans.purchaseLabel')} type="number" step="0.01" value={assetForm.purchase_cost} onChange={(e) => setAssetForm({ ...assetForm, purchase_cost: e.target.value })} placeholder="4500.00" required />
              <Input label={t(language, 'loans.salvageLabel')} type="number" step="0.01" value={assetForm.salvage_value} onChange={(e) => setAssetForm({ ...assetForm, salvage_value: e.target.value })} placeholder="200.00" required />
              <Input label={t(language, 'loans.lifeLabel')} type="number" value={assetForm.useful_life} onChange={(e) => setAssetForm({ ...assetForm, useful_life: e.target.value })} placeholder="36" required />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setAssetOpen(false)}>{t(language, 'common.cancel')}</Button>
              <Button type="submit" variant="default">{t(language, 'loans.createAsset')}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
