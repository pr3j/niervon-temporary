'use client'
import * as React from 'react'
import { useNavigate } from 'react-router-dom'
import { useStore } from '@/store'
import { t, tf, accountTypeLabel } from '@/i18n/dict'
import { formatMoney, formatDate, minorToMajor } from '@/utils/helpers'
import {
  Card, CardHeader, CardTitle, CardDescription, CardContent,
} from '@/components/ui/Card'
import { StatCard } from '@/components/charts/StatCard'
import { LineChartComponent } from '@/components/charts/FinancialCharts'
import { Button } from '@/components/ui/Button'
import { Badge } from '@/components/ui/Badge'
import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '@/components/ui/Table'
import {
  CreditCard,
  TrendingUp,
  TrendingDown,
  DollarSign,
  Activity,
  Calendar,
  Plus,
  ArrowUpRight,
  ArrowDownRight,
} from 'lucide-react'
import { AreaChartComponent } from '@/components/charts/FinancialCharts'

export function Dashboard() {
  const { accounts, transactions, currency, language } = useStore()
  const navigate = useNavigate()

  // Real numbers only: fresh app starts at zero, no demo data.
  const totalIncome = transactions
    .filter((t) => t.amount.minor_units > 0)
    .reduce((sum, t) => sum + t.amount.minor_units, 0)
  const totalExpenses = transactions
    .filter((t) => t.amount.minor_units < 0)
    .reduce((sum, t) => sum + Math.abs(t.amount.minor_units), 0)
  const netFlow = totalIncome - totalExpenses
  const totalBalance = netFlow

  const recentTransactions = transactions.slice(-5).reverse()
  const hasData = transactions.length > 0

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight bg-gradient-to-r from-foreground via-primary to-emerald-400 bg-clip-text text-transparent">
            {t(language, 'dash.title')}
          </h1>
          <p className="text-muted-foreground mt-1">{t(language, 'dash.welcome')}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={() => navigate('/transactions')}><Plus className="h-4 w-4 me-2" /> {t(language, 'dash.addTx')}</Button>
          <Button size="sm" onClick={() => navigate('/accounts')}><Plus className="h-4 w-4 me-2" /> {t(language, 'dash.newAccount')}</Button>
        </div>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
        <StatCard
          title={t(language, 'dash.totalBalance')}
          value={formatMoney(totalBalance, currency)}
          change={hasData ? tf(language, 'dash.txCount', { n: transactions.length }) : t(language, 'dash.noTx')}
          changeType="positive"
          icon={<DollarSign className="h-5 w-5" />}
          trend={hasData ? transactions.slice(-6).map((t) => t.amount.minor_units) : [0]}
          sparklineColor="hsl(var(--primary))"
        />
        <StatCard
          title={t(language, 'dash.totalIncome')}
          value={formatMoney(totalIncome, currency)}
          change={hasData ? t(language, 'dash.fromTx') : t(language, 'dash.noTx')}
          changeType="positive"
          icon={<TrendingUp className="h-5 w-5" />}
          trend={[totalIncome]}
          sparklineColor="#10b981"
        />
        <StatCard
          title={t(language, 'dash.totalExpenses')}
          value={formatMoney(totalExpenses, currency)}
          change={hasData ? t(language, 'dash.fromTx') : t(language, 'dash.noTx')}
          changeType="positive"
          icon={<TrendingDown className="h-5 w-5" />}
          trend={[totalExpenses]}
          sparklineColor="#f43f5e"
        />
        <StatCard
          title={t(language, 'dash.netFlow')}
          value={formatMoney(netFlow, currency)}
          change={hasData ? t(language, 'dash.fromTx') : t(language, 'dash.fresh')}
          changeType="positive"
          icon={<Activity className="h-5 w-5" />}
          trend={[netFlow]}
          sparklineColor="#8b5cf6"
        />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        <Card className="lg:col-span-2">
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>{t(language, 'dash.cashflow')}</CardTitle>
            <CardDescription>{t(language, 'dash.balanceOverTime')}</CardDescription>
          </CardHeader>
          <CardContent>
            {hasData ? (
              <AreaChartComponent
                data={transactions.slice(-12).map((tx) => ({
                  date: tx.date,
                  balance: minorToMajor(tx.amount.minor_units, tx.amount.currency),
                }))}
                xKey="date"
                yKeys={['balance']}
                height={300}
                labels={{ balance: t(language, 'common.amount') }}
              />
            ) : (
              <div className="h-[300px] flex flex-col items-center justify-center text-center gap-3">
                <p className="font-medium">{t(language, 'dash.noCashflow')}</p>
                <p className="text-sm text-muted-foreground">{t(language, 'dash.noCashflowSub')}</p>
                <Button size="sm" onClick={() => navigate('/transactions')}><Plus className="h-4 w-4 me-2" /> {t(language, 'dash.addTx')}</Button>
              </div>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>{t(language, 'dash.expenses')}</CardTitle>
            <CardDescription>{t(language, 'dash.whereMoney')}</CardDescription>
          </CardHeader>
          <CardContent>
            {totalExpenses > 0 ? (
              <div className="space-y-4">
                <div className="space-y-1">
                  <div className="flex justify-between text-sm">
                    <span className="font-medium">{t(language, 'dash.recordedExpenses')}</span>
                    <span className="text-foreground">{formatMoney(totalExpenses, currency)}</span>
                  </div>
                  <div className="h-2 bg-muted rounded-full overflow-hidden">
                    <div className="h-full bg-primary rounded-full transition-all duration-500" style={{ width: '100%' }} />
                  </div>
                </div>
                <p className="text-xs text-muted-foreground">{t(language, 'dash.perCatNote')}</p>
              </div>
            ) : (
              <div className="py-8 text-center">
                <p className="font-medium">{t(language, 'dash.noExpenses')}</p>
                <p className="text-sm text-muted-foreground mt-1">{t(language, 'dash.noExpensesSub')}</p>
              </div>
            )}
          </CardContent>
        </Card>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>{t(language, 'dash.recentTx')}</CardTitle>
            <CardDescription>{t(language, 'dash.latestActivity')}</CardDescription>
          </CardHeader>
          <CardContent>
            {recentTransactions.length > 0 ? (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t(language, 'common.date')}</TableHead>
                    <TableHead>{t(language, 'common.description')}</TableHead>
                    <TableHead className="text-end">{t(language, 'common.amount')}</TableHead>
                    <TableHead>{t(language, 'common.status')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {recentTransactions.map((tx) => (
                    <TableRow key={tx.id}>
                      <TableCell>{formatDate(tx.date)}</TableCell>
                      <TableCell className="font-medium">{tx.description}</TableCell>
                      <TableCell className="text-end font-mono text-rose-500">{formatMoney(tx.amount.minor_units, tx.amount.currency)}</TableCell>
                    <TableCell>
                      <Badge variant="success">{t(language, 'common.posted')}</Badge>
                    </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            ) : (
              <div className="py-8 text-center">
                <p className="font-medium">{t(language, 'dash.noTx')}</p>
                <p className="text-sm text-muted-foreground mt-1">{t(language, 'dash.noTxSub')}</p>
              </div>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>{t(language, 'dash.accountBalances')}</CardTitle>
            <CardDescription>{t(language, 'dash.balancesByAccount')}</CardDescription>
          </CardHeader>
          <CardContent>
            {accounts.length > 0 ? (
              <div className="space-y-4">
                {accounts.map((account) => (
                  <div key={account.id} className="flex items-center justify-between p-3 rounded-lg bg-muted/50 hover:bg-muted transition-colors">
                    <div className="flex items-center gap-3">
                      <div className="p-2 rounded-lg bg-primary/10 text-primary">
                        <CreditCard className="h-4 w-4" />
                      </div>
                      <div>
                        <p className="font-medium">{account.name}</p>
                        <p className="text-xs text-muted-foreground">{account.code} • {accountTypeLabel(language, account.account_type)}</p>
                      </div>
                    </div>
                    <span className="font-mono font-medium text-foreground">
                      {formatMoney(0, currency)}
                    </span>
                  </div>
                ))}
              </div>
            ) : (
              <div className="py-8 text-center">
                <p className="font-medium">{t(language, 'dash.noAccounts')}</p>
                <p className="text-sm text-muted-foreground mt-1">{t(language, 'dash.noAccountsSub')}</p>
                <Button size="sm" className="mt-3" onClick={() => navigate('/accounts')}><Plus className="h-4 w-4 me-2" /> {t(language, 'dash.newAccount')}</Button>
              </div>
            )}
          </CardContent>
        </Card>
      </div>

      <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>{t(language, 'dash.quickActions')}</CardTitle>
            <CardDescription>{t(language, 'dash.commonTasks')}</CardDescription>
          </CardHeader>
          <CardContent>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
            <Button variant="outline" className="h-24 flex flex-col gap-2 justify-center" onClick={() => navigate('/transactions')}>
              <DollarSign className="h-8 w-8 mx-auto" />
              <span className="font-medium">{t(language, 'dash.recordIncome')}</span>
            </Button>
            <Button variant="outline" className="h-24 flex flex-col gap-2 justify-center" onClick={() => navigate('/transactions')}>
              <CreditCard className="h-8 w-8 mx-auto" />
              <span className="font-medium">{t(language, 'dash.addExpense')}</span>
            </Button>
            <Button variant="outline" className="h-24 flex flex-col gap-2 justify-center" onClick={() => navigate('/recurring')}>
              <Calendar className="h-8 w-8 mx-auto" />
              <span className="font-medium">{t(language, 'dash.setupRecurring')}</span>
            </Button>
            <Button variant="outline" className="h-24 flex flex-col gap-2 justify-center" onClick={() => navigate('/forecast')}>
              <ArrowUpRight className="h-8 w-8 mx-auto" />
              <span className="font-medium">{t(language, 'dash.runForecast')}</span>
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}