'use client'
import * as React from 'react'
import { cn } from '@/utils/helpers'

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement> {
  variant?: 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info'
}

const Badge = React.forwardRef<HTMLSpanElement, BadgeProps>(
  ({ className, variant = 'default', ...props }, ref) => {
    const variants = {
      default: 'bg-primary text-primary-foreground hover:bg-primary/80',
      secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
      destructive: 'bg-rose-500 text-white hover:bg-rose-600',
      outline: 'text-foreground border border-input',
      success: 'bg-emerald-500 text-white hover:bg-emerald-600',
      warning: 'bg-amber-500 text-white hover:bg-amber-600',
      info: 'bg-niervon-500 text-white hover:bg-niervon-600',
    }

    return (
      <span
        ref={ref}
        className={cn(
          'inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-semibold transition-colors',
          variants[variant],
          className
        )}
        {...props}
      />
    )
  }
)
Badge.displayName = 'Badge'

export { Badge }