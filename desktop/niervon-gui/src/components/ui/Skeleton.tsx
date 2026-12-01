'use client'
import * as React from 'react'
import { cn } from '@/utils/helpers'

export interface SkeletonProps extends React.HTMLAttributes<HTMLDivElement> {
  variant?: 'text' | 'circular' | 'rectangular'
}

const Skeleton = React.forwardRef<HTMLDivElement, SkeletonProps>(
  ({ className, variant = 'text', ...props }, ref) => {
    const variants = {
      text: 'h-4 w-full',
      circular: 'h-10 w-10 rounded-full',
      rectangular: 'h-20 w-full rounded-lg',
    }

    return (
      <div
        ref={ref}
        className={cn('animate-pulse bg-muted', variants[variant], className)}
        {...props}
      />
    )
  }
)
Skeleton.displayName = 'Skeleton'

export { Skeleton }