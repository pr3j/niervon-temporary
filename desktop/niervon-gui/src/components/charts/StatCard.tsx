'use client'
import { cn } from '@/utils/helpers'

export interface StatCardProps {
  title: string
  value: string
  change?: string
  changeType?: 'positive' | 'negative' | 'neutral'
  icon?: React.ReactNode
  trend?: number[]
  sparklineColor?: string
  className?: string
}

export function StatCard({ title, value, change, changeType = 'neutral', icon, trend, sparklineColor, className }: StatCardProps) {
  return (
    <div className={cn('group', className)}>
      <div className="glass rounded-xl p-6 transition-all duration-300 hover:border-primary/30 hover:shadow-lg hover:shadow-primary/10">
        <div className="flex items-start justify-between">
          <div>
            <p className="text-sm font-medium text-muted-foreground">{title}</p>
            <p className="mt-2 text-3xl font-bold text-foreground">{value}</p>
            {change && (
              <p className={cn('mt-1 text-sm font-medium flex items-center gap-1', {
                'text-emerald-500': changeType === 'positive',
                'text-rose-500': changeType === 'negative',
                'text-muted-foreground': changeType === 'neutral',
              })}>
                {change}
              </p>
            )}
          </div>
          {icon && (
            <div className={cn('p-3 rounded-xl bg-primary/10 text-primary', 'group-hover:bg-primary/20 transition-colors')}>
              {icon}
            </div>
          )}
        </div>
        {trend && trend.length > 0 && (
          <div className="mt-4 h-12 w-full">
            <svg viewBox="0 0 100 40" preserveAspectRatio="none" className="w-full h-full">
              <path
                d={generateSparklinePath(trend)}
                stroke={sparklineColor || 'hsl(var(--primary))'}
                strokeWidth="2"
                fill="none"
                className="transition-opacity duration-300 group-hover:opacity-100 opacity-60"
              />
            </svg>
          </div>
        )}
      </div>
    </div>
  )
}

function generateSparklinePath(data: number[]): string {
  if (data.length < 2) return ''
  const min = Math.min(...data)
  const max = Math.max(...data)
  const range = max - min || 1
  const width = 100
  const height = 40
  const padding = 4

  return data
    .map((value, index) => {
      const x = (index / (data.length - 1)) * (width - padding * 2) + padding
      const y = height - padding - ((value - min) / range) * (height - padding * 2)
      return `${index === 0 ? 'M' : 'L'} ${x.toFixed(1)} ${y.toFixed(1)}`
    })
    .join(' ')
}