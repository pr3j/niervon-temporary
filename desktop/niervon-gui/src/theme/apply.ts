import type { UserTheme } from '@/api'

/** ThemeColors keys that hold colors (everything except `radius`). */
export const THEME_COLOR_FIELDS = [
  'primary',
  'primary_foreground',
  'secondary',
  'secondary_foreground',
  'background',
  'foreground',
  'muted',
  'muted_foreground',
  'accent',
  'accent_foreground',
  'destructive',
  'destructive_foreground',
  'border',
  'input',
  'ring',
] as const

export type ThemeColorField = (typeof THEME_COLOR_FIELDS)[number]

const VAR: Record<ThemeColorField | 'radius', string> = {
  primary: '--primary',
  primary_foreground: '--primary-foreground',
  secondary: '--secondary',
  secondary_foreground: '--secondary-foreground',
  background: '--background',
  foreground: '--foreground',
  muted: '--muted',
  muted_foreground: '--muted-foreground',
  accent: '--accent',
  accent_foreground: '--accent-foreground',
  destructive: '--destructive',
  destructive_foreground: '--destructive-foreground',
  border: '--border',
  input: '--input',
  ring: '--ring',
  radius: '--radius',
}

/**
 * Apply a UserTheme to the whole app. Colors are stored as
 * `hsl(H S% L%)` strings (or any CSS color) and set as inline custom
 * properties, so they win over both `:root` and `.light` bases. The light
 * base class follows `is_dark` so surfaces without explicit vars stay
 * coherent.
 */
export function applyUserTheme(theme: UserTheme) {
  const root = document.documentElement
  for (const field of THEME_COLOR_FIELDS) {
    root.style.setProperty(VAR[field], theme.colors[field])
  }
  root.style.setProperty(VAR.radius, theme.colors.radius)
  root.classList.toggle('light', !theme.is_dark)
  root.style.colorScheme = theme.is_dark ? 'dark' : 'light'
}

/** Inline vars object for scoping a theme to a preview container. */
export function themeVars(theme: UserTheme): Record<string, string> {
  const vars: Record<string, string> = {}
  for (const field of THEME_COLOR_FIELDS) {
    vars[VAR[field]] = theme.colors[field]
  }
  vars[VAR.radius] = theme.colors.radius
  return vars
}

// ---------- color conversions (pickers speak hex, themes speak hsl) ----------

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n))
}

/** #rrggbb -> `hsl(H S% L%)` */
export function hexToHslCss(hex: string): string {
  let h = hex.replace('#', '')
  if (h.length === 3) {
    h = h.split('').map((c) => c + c).join('')
  }
  const r = parseInt(h.slice(0, 2), 16) / 255
  const g = parseInt(h.slice(2, 4), 16) / 255
  const b = parseInt(h.slice(4, 6), 16) / 255
  const max = Math.max(r, g, b)
  const min = Math.min(r, g, b)
  const l = (max + min) / 2
  let hh = 0
  let s = 0
  if (max !== min) {
    const d = max - min
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min)
    switch (max) {
      case r:
        hh = (g - b) / d + (g < b ? 6 : 0)
        break
      case g:
        hh = (b - r) / d + 2
        break
      default:
        hh = (r - g) / d + 4
    }
    hh *= 60
  }
  return `hsl(${Math.round(hh)} ${Math.round(s * 100)}% ${Math.round(l * 100)}%)`
}

/** `hsl(H S% L%)` (or #hex passthrough) -> #rrggbb for `<input type=color>`. */
export function cssToHex(css: string): string {
  const t = css.trim()
  if (t.startsWith('#')) {
    if (t.length === 4) {
      const [r, g, b] = t.slice(1).split('')
      return `#${r}${r}${g}${g}${b}${b}`
    }
    return t.slice(0, 7)
  }
  const m = t.match(/hsl\(\s*([\d.]+)\s+([\d.]+)%\s+([\d.]+)%\s*\)/i)
  if (!m) return '#808080'
  const h = ((parseFloat(m[1]) % 360) + 360) % 360
  const s = clamp(parseFloat(m[2]) / 100, 0, 1)
  const l = clamp(parseFloat(m[3]) / 100, 0, 1)
  const c = (1 - Math.abs(2 * l - 1)) * s
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1))
  const mm = l - c / 2
  let r = 0
  let g = 0
  let b = 0
  if (h < 60) {
    r = c
    g = x
  } else if (h < 120) {
    r = x
    g = c
  } else if (h < 180) {
    g = c
    b = x
  } else if (h < 240) {
    g = x
    b = c
  } else if (h < 300) {
    r = x
    b = c
  } else {
    r = c
    b = x
  }
  const to = (v: number) => Math.round((v + mm) * 255).toString(16).padStart(2, '0')
  return `#${to(r)}${to(g)}${to(b)}`
}

/** Blank custom theme cloned from a base, ready for the studio. */
export function newCustomTheme(base: UserTheme, name: string): UserTheme {
  const now = new Date().toISOString()
  return {
    ...base,
    colors: { ...base.colors },
    id: crypto.randomUUID(),
    name,
    created_at: now,
    updated_at: now,
  }
}
