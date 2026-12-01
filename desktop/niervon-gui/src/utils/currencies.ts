// The one currency list for the whole app. Codes are plain ISO 4217
// three-letter strings, exactly what the ledger engine validates, so every
// entry here round-trips through the backend unchanged.

export interface CurrencyInfo {
  code: string
  name: string
  /** Decimal places of the minor unit (mirrors core's currency table). */
  decimals: number
}

// Same exceptions the engine special-cases; everything else is 2 decimals.
const ZERO_DECIMAL = new Set(['JPY', 'KRW', 'VND', 'IRR'])
const THREE_DECIMAL = new Set(['BHD', 'KWD', 'OMR', 'JOD'])

function decimalsFor(code: string): number {
  if (ZERO_DECIMAL.has(code)) return 0
  if (THREE_DECIMAL.has(code)) return 3
  return 2
}

const CODES: Array<[string, string]> = [
  ['USD', 'US Dollar'],
  ['EUR', 'Euro'],
  ['GBP', 'British Pound'],
  ['IRR', 'Iranian Rial'],
  ['SAR', 'Saudi Riyal'],
  ['AED', 'UAE Dirham'],
  ['QAR', 'Qatari Riyal'],
  ['KWD', 'Kuwaiti Dinar'],
  ['BHD', 'Bahraini Dinar'],
  ['OMR', 'Omani Rial'],
  ['JOD', 'Jordanian Dinar'],
  ['IQD', 'Iraqi Dinar'],
  ['LBP', 'Lebanese Pound'],
  ['TRY', 'Turkish Lira'],
  ['JPY', 'Japanese Yen'],
  ['CNY', 'Chinese Yuan'],
  ['HKD', 'Hong Kong Dollar'],
  ['KRW', 'South Korean Won'],
  ['TWD', 'New Taiwan Dollar'],
  ['SGD', 'Singapore Dollar'],
  ['MYR', 'Malaysian Ringgit'],
  ['THB', 'Thai Baht'],
  ['IDR', 'Indonesian Rupiah'],
  ['PHP', 'Philippine Peso'],
  ['VND', 'Vietnamese Dong'],
  ['INR', 'Indian Rupee'],
  ['PKR', 'Pakistani Rupee'],
  ['BDT', 'Bangladeshi Taka'],
  ['LKR', 'Sri Lankan Rupee'],
  ['NPR', 'Nepalese Rupee'],
  ['CAD', 'Canadian Dollar'],
  ['AUD', 'Australian Dollar'],
  ['NZD', 'New Zealand Dollar'],
  ['CHF', 'Swiss Franc'],
  ['SEK', 'Swedish Krona'],
  ['NOK', 'Norwegian Krone'],
  ['DKK', 'Danish Krone'],
  ['ISK', 'Icelandic Krona'],
  ['PLN', 'Polish Zloty'],
  ['CZK', 'Czech Koruna'],
  ['HUF', 'Hungarian Forint'],
  ['RON', 'Romanian Leu'],
  ['BGN', 'Bulgarian Lev'],
  ['RUB', 'Russian Ruble'],
  ['UAH', 'Ukrainian Hryvnia'],
  ['KZT', 'Kazakhstani Tenge'],
  ['GEL', 'Georgian Lari'],
  ['AZN', 'Azerbaijani Manat'],
  ['UZS', 'Uzbekistani Som'],
  ['ILS', 'Israeli Shekel'],
  ['EGP', 'Egyptian Pound'],
  ['MAD', 'Moroccan Dirham'],
  ['TND', 'Tunisian Dinar'],
  ['NGN', 'Nigerian Naira'],
  ['KES', 'Kenyan Shilling'],
  ['GHS', 'Ghanaian Cedi'],
  ['TZS', 'Tanzanian Shilling'],
  ['ETB', 'Ethiopian Birr'],
  ['ZAR', 'South African Rand'],
  ['BRL', 'Brazilian Real'],
  ['ARS', 'Argentine Peso'],
  ['CLP', 'Chilean Peso'],
  ['COP', 'Colombian Peso'],
  ['PEN', 'Peruvian Sol'],
  ['UYU', 'Uruguayan Peso'],
]

export const CURRENCIES: CurrencyInfo[] = CODES.map(([code, name]) => ({
  code,
  name,
  decimals: decimalsFor(code),
}))

export function currencyDecimals(code: string | undefined | null): number {
  if (!code) return 2
  return decimalsFor(code.toUpperCase())
}

export const CURRENCY_OPTIONS = CURRENCIES.map((c) => ({
  value: c.code,
  label: `${c.code} - ${c.name}`,
}))

type CurrencyNames = { of: (code: string) => string | undefined }
const DisplayNamesCtor = (
  Intl as unknown as { DisplayNames?: new (locales: string[], options: { type: 'currency' }) => CurrencyNames }
).DisplayNames

const nameCache = new Map<string, CurrencyNames | null>()

function namesFor(locale: string): CurrencyNames | null {
  if (!DisplayNamesCtor) return null
  if (!nameCache.has(locale)) {
    try {
      nameCache.set(locale, new DisplayNamesCtor([locale], { type: 'currency' }))
    } catch {
      nameCache.set(locale, null)
    }
  }
  return nameCache.get(locale) ?? null
}

/** Currency picker options with names in the user's language. */
export function currencyOptions(locale: string): Array<{ value: string; label: string }> {
  const names = namesFor(locale)
  return CURRENCIES.map((c) => {
    let name = c.name
    try {
      name = names?.of(c.code) || c.name
    } catch {
      name = c.name
    }
    return { value: c.code, label: `${c.code} - ${name}` }
  })
}
