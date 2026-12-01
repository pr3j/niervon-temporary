'use client'
import * as React from 'react'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/Card'
import { Button } from '@/components/ui/Button'
import { Input } from '@/components/ui/Input'
import { Select } from '@/components/ui/Select'
import { LineChartComponent } from '@/components/charts/FinancialCharts'
import { Calendar, TrendingUp, Download, RefreshCw } from 'lucide-react'
import { formatMoney, formatDate, minorToMajor } from '@/utils/helpers'
import { getCashFlowForecast, getAccounts, Account, CashFlowForecast, ForecastPoint } from '@/api'
import { useStore } from '@/store'
import { t } from '@/i18n/dict'
import { currencyDecimals } from '@/utils/currencies'

export function Forecast() {
  const { currency, language } = useStore()
  const [accounts, setAccounts] = React.useState<Account[]>([])
  const [forecast, setForecast] = React.useState<CashFlowForecast | null>(null)
  const [loading, setLoading] = React.useState(false)
  const [formData, setFormData] = React.useState({
    account_id: '',
    start_date: new Date().toISOString().split('T')[0],
    end_date: new Date(Date.now() + 90 * 24 * 60 * 60 * 1000).toISOString().split('T')[0],
  })

  const runForecast = React.useCallback(async (override?: Partial<typeof formData>) => {
    const next = { ...formData, ...override }
    if (!next.account_id) return
    setLoading(true)
    try {
      const data = await getCashFlowForecast({
        account_id: next.account_id,
        currency,
        start_date: next.start_date,
        end_date: next.end_date,
      })
      setForecast(data)
    } catch (error) {
      console.error('Forecast failed:', error)
    } finally {
      setLoading(false)
    }
  }, [formData, currency])

  React.useEffect(() => {
    const load = async () => {
      try {
        const a = await getAccounts()
        setAccounts(a)
        if (a.length > 0) {
          setFormData(prev => ({ ...prev, account_id: a[0].id }))
          runForecast({ account_id: a[0].id })
        }
      } catch (error) {
        console.error('Failed to load forecast data:', error)
      }
    }
    load()
    // Runs once on mount; subsequent refreshes come from the controls.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const points: ForecastPoint[] = forecast?.points ?? []
  const minPoint = points.length > 0 ? points.reduce((a, b) => (b.balance_minor_units < a.balance_minor_units ? b : a)) : null
  const endPoint = points.length > 0 ? points[points.length - 1] : null

  const exportCsv = () => {
    if (points.length === 0) return
    const header = [t(language, 'common.date'), t(language, 'common.balance'), t(language, 'common.status')]
    const rows = points.map(p => [
      p.date,
      minorToMajor(p.balance_minor_units, p.currency).toFixed(currencyDecimals(p.currency)),
      p.kind,
    ])
    const csv = [header, ...rows].map(row => row.join(',')).join('\n')
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const link = document.createElement('a')
    link.href = url
    link.download = `niervon-forecast-${formData.start_date}.csv`
    link.click()
    URL.revokeObjectURL(url)
  }

  return (
    <div className="space-y-6 animate-in">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">{t(language, 'page.forecastT')}</h1>
          <p className="text-muted-foreground mt-1">{t(language, 'page.forecastS')}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" onClick={() => runForecast()} disabled={loading}>
            <RefreshCw className={`h-4 w-4 me-2 ${loading ? 'animate-spin' : ''}`} />
            {t(language, 'common.refresh')}
          </Button>
          <Button variant="outline" onClick={exportCsv} disabled={points.length === 0}>
            <Download className="h-4 w-4 me-2" />
            {t(language, 'common.export')}
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
        <Card>
          <CardContent className="pt-6">
            <div className="flex items-center gap-4">
              <div className="p-3 rounded-xl bg-primary/10 text-primary">
                <Calendar className="h-6 w-6" />
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'forecast.period')}</p>
                <p className="font-medium">{formatDate(formData.start_date)} - {formatDate(formData.end_date)}</p>
              </div>
            </div>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="flex items-center gap-4">
              <div className="p-3 rounded-xl bg-emerald-500/10 text-emerald-500">
                <TrendingUp className="h-6 w-6" />
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'forecast.currentBalance')}</p>
                <p className="font-medium">{points[0] ? formatMoney(points[0].balance_minor_units, points[0].currency) : '-'}</p>
              </div>
            </div>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="flex items-center gap-4">
              <div className="p-3 rounded-xl bg-amber-500/10 text-amber-500">
                <TrendingUp className="h-6 w-6" />
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'forecast.projectedLow')}</p>
                <p className="font-medium text-rose-500">{minPoint ? formatMoney(minPoint.balance_minor_units, minPoint.currency) : '-'}</p>
              </div>
            </div>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="flex items-center gap-4">
              <div className="p-3 rounded-xl bg-blue-500/10 text-blue-500">
                <TrendingUp className="h-6 w-6" />
              </div>
              <div>
                <p className="text-sm text-muted-foreground">{t(language, 'forecast.projectedEnd')}</p>
                <p className="font-medium">{endPoint ? formatMoney(endPoint.balance_minor_units, endPoint.currency) : '-'}</p>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader className="flex flex-col lg:flex-row lg:items-center justify-between gap-3">
          <CardTitle>{t(language, 'forecast.projection')}</CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <Select
              value={formData.account_id}
              onChange={(e) => {
                setFormData(prev => ({ ...prev, account_id: e.target.value }))
                runForecast({ account_id: e.target.value })
              }}
              options={accounts.map(a => ({ value: a.id, label: `${a.code} · ${a.name}` }))}
              placeholder={t(language, 'transactions.selectAccount')}
              className="w-48"
            />
            <Input
              type="date"
              value={formData.start_date}
              onChange={(e) => {
                setFormData(prev => ({ ...prev, start_date: e.target.value }))
                runForecast({ start_date: e.target.value })
              }}
              className="w-36"
            />
            <span className="text-muted-foreground">{t(language, 'common.to')}</span>
            <Input
              type="date"
              value={formData.end_date}
              onChange={(e) => {
                setFormData(prev => ({ ...prev, end_date: e.target.value }))
                runForecast({ end_date: e.target.value })
              }}
              className="w-36"
            />
          </div>
        </CardHeader>
        <CardContent>
          {points.length > 0 ? (
            <LineChartComponent
              data={points.map((p) => ({
                date: formatDate(p.date),
                balance: minorToMajor(p.balance_minor_units, p.currency),
              }))}
              xKey="date"
              yKeys={['balance']}
              labels={{ balance: t(language, 'common.balance') }}
              height={400}
            />
          ) : (
            <div className="h-96 flex items-center justify-center text-center text-muted-foreground px-6">
              {t(language, 'forecast.empty')}
            </div>
          )}
        </CardContent>
      </Card>

      {points.length > 0 && (
        <Card>
          <CardHeader>
            <CardTitle>{t(language, 'forecast.upcoming')}</CardTitle>
          </CardHeader>
          <CardContent>
            <div className="space-y-2 max-h-64 overflow-y-auto">
              {points
                .filter((p) => p.kind === 'Scheduled')
                .slice(0, 10)
                .map((p, i) => (
                  <div key={i} className="flex items-center justify-between p-3 rounded-lg bg-muted/50">
                    <div className="flex items-center gap-3">
                      <div className="p-2 rounded-lg bg-rose-500/10 text-rose-500">
                        <Calendar className="h-4 w-4" />
                      </div>
                      <div>
                        <p className="font-medium">{formatDate(p.date)}</p>
                        <p className="text-sm text-muted-foreground">{t(language, 'forecast.scheduledBalance')}</p>
                      </div>
                    </div>
                    <span className="font-mono text-rose-500">{formatMoney(p.balance_minor_units, p.currency)}</span>
                  </div>
                ))}
            </div>
          </CardContent>
        </Card>
      )}
    </div>
  )
}
