import { clsx, type ClassValue } from 'clsx'
import { twMerge } from 'tailwind-merge'
import { currencyDecimals } from './currencies'
import { localeFor } from '@/i18n/dict'

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs))
}

let formatLocale = 'en-US'

export function setFormatLocale(lang: string | undefined | null) {
  formatLocale = localeFor(lang)
}

export function formatMoney(minorUnits: number, currency: string = 'USD'): string {
  const decimals = currencyDecimals(currency)
  const factor = 10 ** decimals
  const sign = minorUnits < 0 ? '-' : ''
  const formatted = new Intl.NumberFormat(formatLocale, {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  }).format(Math.abs(minorUnits) / factor)
  return `${sign}${currency} ${formatted}`
}

/** Major-unit number for charts and inline math (divides by 10^decimals). */
export function minorToMajor(minorUnits: number, currency?: string): number {
  return minorUnits / 10 ** currencyDecimals(currency)
}

export function parseMoney(value: string, currency: string = 'USD'): number {
  const cleaned = value.replace(/[^0-9.-]/g, '')
  const num = parseFloat(cleaned)
  const decimals = currencyDecimals(currency)
  return Math.round(num * 10 ** decimals)
}

function toLocalDate(date: string | Date): Date {
  if (date instanceof Date) return date
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(date)
  if (match) return new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]))
  return new Date(date)
}

export function formatDate(date: string | Date): string {
  return new Intl.DateTimeFormat(formatLocale, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  }).format(toLocalDate(date))
}

export function formatDateShort(date: string | Date): string {
  return new Intl.DateTimeFormat(formatLocale, {
    month: 'short',
    day: 'numeric',
  }).format(toLocalDate(date))
}

export function formatPercent(value: number): string {
  return `${(value * 100).toFixed(1)}%`
}

export function generateId(prefix: string = ''): string {
  return `${prefix}${Date.now()}-${Math.random().toString(36).substring(2, 9)}`
}

export function debounce<T extends (...args: unknown[]) => unknown>(
  fn: T,
  ms: number
): (...args: Parameters<T>) => void {
  let timeoutId: ReturnType<typeof setTimeout>
  return (...args: Parameters<T>) => {
    clearTimeout(timeoutId)
    timeoutId = setTimeout(() => fn(...args), ms)
  }
}

export function throttle<T extends (...args: unknown[]) => unknown>(
  fn: T,
  ms: number
): (...args: Parameters<T>) => void {
  let lastRun = 0
  return (...args: Parameters<T>) => {
    const now = Date.now()
    if (now - lastRun >= ms) {
      fn(...args)
      lastRun = now
    }
  }
}

export function getContrastColor(hexColor: string): string {
  const r = parseInt(hexColor.slice(1, 3), 16)
  const g = parseInt(hexColor.slice(3, 5), 16)
  const b = parseInt(hexColor.slice(5, 7), 16)
  const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255
  return luminance > 0.5 ? '#000000' : '#ffffff'
}

export function interpolateColor(color1: string, color2: string, factor: number): string {
  const r1 = parseInt(color1.slice(1, 3), 16)
  const g1 = parseInt(color1.slice(3, 5), 16)
  const b1 = parseInt(color1.slice(5, 7), 16)
  const r2 = parseInt(color2.slice(1, 3), 16)
  const g2 = parseInt(color2.slice(3, 5), 16)
  const b2 = parseInt(color2.slice(5, 7), 16)
  const r = Math.round(r1 + (r2 - r1) * factor)
  const g = Math.round(g1 + (g2 - g1) * factor)
  const b = Math.round(b1 + (b2 - b1) * factor)
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${b.toString(16).padStart(2, '0')}`
}