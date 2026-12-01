'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Select } from '@/components/ui/Select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/Table'
import { Badge } from '@/components/ui/Badge'
import { Tabs, TabList, TabTrigger, TabContent } from '@/components/ui/Tabs'
import { Download, Calculator, TrendingUp, Building2, Check, X } from 'lucide-react'
import { formatMoney } from '@/utils/helpers'
import { getFinancialPosition, getIncomeStatement, getAccounts, FinancialPosition, IncomeStatement, Account } from '@/api'
import { useStore } from '@/store'
import { t, accountTypeLabel } from '@/i18n/dict'

export function Reports() {
  const { currency, language } = useStore()
  const [position, setPosition] = React.useState<FinancialPosition | null>(null)
  const [incomeStatement, setIncomeStatement] = React.useState<IncomeStatement | null>(null)
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [period, setPeriod] = React.useState('current')

  React.useEffect(() => {
    loadReports()
    loadAccounts()
  }, [])

  const loadReports = async () => {
    try {
      const [pos, inc] = await Promise.all([
        getFinancialPosition(currency),
        getIncomeStatement(currency),
      ])
      setPosition(pos)
      setIncomeStatement(inc)
    } catch (error) {
      console.error('Failed to load reports:', error)
    }
  }

  const loadAccounts = async () => {
    try {
      const data = await getAccounts()
      setAccounts(data)
    } catch (error) {
      console.error('Failed to load accounts:', error)
    }
  }

  const accountName = (id: string) => {
    const account = accounts.find((a) => a.id === id)
    return account ? `${account.code} · ${account.name}` : id.slice(0, 8)
  }

  const revenueTotal = incomeStatement?.total_revenue_minor_units ?? 0
  const expenseTotal = incomeStatement?.total_expenses_minor_units ?? 0
  const liabilitiesPlusEquity = position
    ? position.total_liabilities_minor_units + position.total_equity_minor_units + position.unclosed_net_income_minor_units
    : 0
  const balanced = position ? position.total_assets_minor_units === liabilitiesPlusEquity : false

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.reportsT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.reportsS')}</p>
        </div>
        <div className="flex gap-2">
          <Select
            value={period}
            onChange={(e) => setPeriod(e.target.value)}
            options={[
              { value: 'current', label: t(language, 'reports.periodCurrent') },
              { value: 'monthly', label: t(language, 'reports.periodMonthly') },
              { value: 'quarterly', label: t(language, 'reports.periodQuarterly') },
              { value: 'yearly', label: t(language, 'reports.periodYearly') },
            ]}
            className="w-48"
          />
          <Button variant="outline" onClick={() => window.print()}>
            <Download className="h-4 w-4 me-2" />
            {t(language, 'reports.exportPdf')}
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <Card>
          <CardHeader className="flex flex-row items-center justify-between">
            <CardTitle>{t(language, 'reports.totalAssets')}</CardTitle>
            <Building2 className="h-4 w-4 text-muted-foreground" />
          </CardHeader>
          <CardContent>
            <div className="text-3xl font-bold">{position ? formatMoney(position.total_assets_minor_units, currency) : '-'}</div>
            <p className="text-sm text-muted-foreground">{t(language, 'reports.vsLiabEq')}</p>
          </CardContent>
        </Card>
        <Card>
          <CardHeader className="flex flex-row items-center justify-between">
            <CardTitle>{t(language, 'reports.totalLiabilities')}</CardTitle>
            <Calculator className="h-4 w-4 text-muted-foreground" />
          </CardHeader>
          <CardContent>
            <div className="text-3xl font-bold">{position ? formatMoney(position.total_liabilities_minor_units, currency) : '-'}</div>
            <p className="text-sm text-muted-foreground">{t(language, 'reports.outstanding')}</p>
          </CardContent>
        </Card>
        <Card>
          <CardHeader className="flex flex-row items-center justify-between">
            <CardTitle>{t(language, 'reports.netIncome')}</CardTitle>
            <TrendingUp className="h-4 w-4 text-muted-foreground" />
          </CardHeader>
          <CardContent>
            <div className="text-3xl font-bold text-emerald-500">{incomeStatement ? formatMoney(incomeStatement.net_income_minor_units, currency) : '-'}</div>
            <p className="text-sm text-muted-foreground">{t(language, 'reports.revMinusExp')}</p>
          </CardContent>
        </Card>
      </div>

      <Tabs defaultValue="position">
        <TabList>
          <TabTrigger value="position">{t(language, 'reports.tabPosition')}</TabTrigger>
          <TabTrigger value="income">{t(language, 'reports.tabIncome')}</TabTrigger>
          <TabTrigger value="accounts">{t(language, 'reports.tabAccounts')}</TabTrigger>
        </TabList>

        <TabContent value="position">
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
            <Card>
              <CardHeader>
                <CardTitle>{t(language, 'reports.balanceSheet')}</CardTitle>
              </CardHeader>
              <CardContent className="space-y-4">
                <div className="space-y-3 p-4 rounded-lg bg-muted/30">
                  <h4 className="font-semibold text-lg">{t(language, 'reports.assets')}</h4>
                  <div className="space-y-2 ms-4">
                    {position && (
                      <div className="flex justify-between">
                        <span>{t(language, 'reports.totalAssets')}</span>
                        <span className="font-bold">{formatMoney(position.total_assets_minor_units, currency)}</span>
                      </div>
                    )}
                  </div>
                </div>
                <div className="space-y-3 p-4 rounded-lg bg-muted/30">
                  <h4 className="font-semibold text-lg">{t(language, 'reports.liabilities')}</h4>
                  <div className="space-y-2 ms-4">
                    {position && (
                      <div className="flex justify-between">
                        <span>{t(language, 'reports.totalLiabilities')}</span>
                        <span className="font-bold">{formatMoney(position.total_liabilities_minor_units, currency)}</span>
                      </div>
                    )}
                  </div>
                </div>
                <div className="space-y-3 p-4 rounded-lg bg-muted/30">
                  <h4 className="font-semibold text-lg">{t(language, 'reports.equity')}</h4>
                  <div className="space-y-2 ms-4">
                    {position && (
                      <>
                        <div className="flex justify-between">
                          <span>{t(language, 'reports.totalEquity')}</span>
                          <span className="font-bold">{formatMoney(position.total_equity_minor_units, currency)}</span>
                        </div>
                        <div className="flex justify-between border-t pt-2">
                          <span>{t(language, 'reports.unclosed')}</span>
                          <span className="font-bold">{formatMoney(position.unclosed_net_income_minor_units, currency)}</span>
                        </div>
                        <div className="flex justify-between border-t pt-2 font-bold text-lg">
                          <span>{t(language, 'reports.total')}</span>
                          <span>{formatMoney(liabilitiesPlusEquity, currency)}</span>
                        </div>
                      </>
                    )}
                  </div>
                </div>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>{t(language, 'reports.equation')}</CardTitle>
              </CardHeader>
              <CardContent>
                {position && (
                  <div className="space-y-4">
                    <div className="p-4 rounded-lg bg-primary/10">
                      <div className="flex justify-between mb-2">
                        <span>{t(language, 'reports.assets')}</span>
                        <span className="font-bold">{formatMoney(position.total_assets_minor_units, currency)}</span>
                      </div>
                      <div className="flex justify-between mb-2">
                        <span>{t(language, 'reports.equationRhs')}</span>
                        <span className="font-bold">{formatMoney(liabilitiesPlusEquity, currency)}</span>
                      </div>
                      <div className="flex justify-between items-center pt-2 border-t">
                        <span className="font-bold">{balanced ? t(language, 'reports.balanced') : t(language, 'reports.unbalanced')}</span>
                        <Badge variant={balanced ? 'success' : 'destructive'}>
                          {balanced ? (
                            <span className="inline-flex items-center gap-1"><Check className="h-3.5 w-3.5" /> {t(language, 'reports.balanced')}</span>
                          ) : (
                            <span className="inline-flex items-center gap-1"><X className="h-3.5 w-3.5" /> {t(language, 'reports.unbalanced')}</span>
                          )}
                        </Badge>
                      </div>
                    </div>
                  </div>
                )}
              </CardContent>
            </Card>
          </div>
        </TabContent>

        <TabContent value="income">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'reports.tabIncome')}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
              <div>
                <h4 className="font-semibold text-lg mb-4 text-emerald-500">{t(language, 'reports.revenue')}</h4>
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'reports.colAccount')}</TableHead>
                      <TableHead className="text-end">{t(language, 'reports.colAmount')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {incomeStatement?.revenue.map((line) => (
                      <TableRow key={line.account_id}>
                        <TableCell>{accountName(line.account_id)}</TableCell>
                        <TableCell className="text-end text-emerald-500 font-mono">{formatMoney(line.balance_minor_units, currency)}</TableCell>
                      </TableRow>
                    ))}
                    <TableRow>
                      <TableCell className="font-bold">{t(language, 'reports.totalRevenue')}</TableCell>
                      <TableCell className="text-end font-bold text-emerald-500">{formatMoney(revenueTotal, currency)}</TableCell>
                    </TableRow>
                  </TableBody>
                </Table>
              </div>
              <div>
                <h4 className="font-semibold text-lg mb-4 text-rose-500">{t(language, 'reports.expenses')}</h4>
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>{t(language, 'reports.colAccount')}</TableHead>
                      <TableHead className="text-end">{t(language, 'reports.colAmount')}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {incomeStatement?.expenses.map((line) => (
                      <TableRow key={line.account_id}>
                        <TableCell>{accountName(line.account_id)}</TableCell>
                        <TableCell className="text-end text-rose-500 font-mono">{formatMoney(line.balance_minor_units, currency)}</TableCell>
                      </TableRow>
                    ))}
                    <TableRow>
                      <TableCell className="font-bold">{t(language, 'reports.totalExpenses')}</TableCell>
                      <TableCell className="text-end font-bold text-rose-500">{formatMoney(expenseTotal, currency)}</TableCell>
                    </TableRow>
                  </TableBody>
                </Table>
              </div>
              <div className="border-t pt-4">
                <div className="flex justify-between text-lg font-bold">
                  <span>{t(language, 'reports.netIncome')}</span>
                  <span className={incomeStatement?.net_income_minor_units ? (incomeStatement.net_income_minor_units >= 0 ? 'text-emerald-500' : 'text-rose-500') : ''}>
                    {incomeStatement ? formatMoney(incomeStatement.net_income_minor_units, currency) : '-'}
                  </span>
                </div>
              </div>
            </CardContent>
          </Card>
        </TabContent>

        <TabContent value="accounts">
          <Card>
            <CardHeader>
              <CardTitle>{t(language, 'reports.tabAccounts')}</CardTitle>
            </CardHeader>
            <CardContent>
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t(language, 'reports.colCode')}</TableHead>
                    <TableHead>{t(language, 'reports.colName')}</TableHead>
                    <TableHead>{t(language, 'reports.colType')}</TableHead>
                    <TableHead>{t(language, 'reports.colCurrency')}</TableHead>
                    <TableHead className="text-end">{t(language, 'reports.colBalance')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {accounts.map((account) => (
                    <TableRow key={account.id}>
                      <TableCell className="font-mono">{account.code}</TableCell>
                      <TableCell>{account.name}</TableCell>
                      <TableCell>
                        <Badge variant="secondary">{accountTypeLabel(language, account.account_type)}</Badge>
                      </TableCell>
                      <TableCell>{currency}</TableCell>
                      <TableCell className="text-end font-mono text-muted-foreground">-</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        </TabContent>
      </Tabs>
    </div>
  )
}
