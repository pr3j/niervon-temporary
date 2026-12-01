'use client'
import * as React from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { openUrl } from '@tauri-apps/plugin-opener'
import { FileUp, Loader2, ShieldCheck } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { Card, CardContent } from '@/components/ui/Card'
import { Separator } from '@/components/ui/Separator'
import { activateLicense, type LicenseStatus } from '@/api'
import { LANGUAGES, dirFor, normalizeLang, type Lang } from '@/i18n/dict'
import { useStore } from '@/store'

interface Copy {
  title: string
  subtitle: string
  choose: string
  busy: string
  hint: string
  getLicense: string
  privacy: string
  errors: Record<string, string>
}

const COPY: Record<Lang, Copy> = {
  en: {
    title: 'Activate Niervon',
    subtitle:
      'Choose the license file you received to unlock the app. The file is checked on this device, so no internet connection is required.',
    choose: 'Choose license file',
    busy: 'Checking license',
    hint: 'Your license is a JSON file issued by DAHGAN after purchase.',
    getLicense: 'Get a license',
    privacy: 'The file is stored on this computer and checked again at every start.',
    errors: {
      no_license: 'No license file found. Choose the file you received.',
      file_unreadable: 'The selected file could not be read. Try again or use the original file.',
      invalid_format: 'This file is not a valid Niervon license.',
      invalid_signature: 'The license signature is not valid. Use the original file from DAHGAN.',
      invalid_expiry: 'The license expiry date is not valid.',
      expired: 'This license has expired. Please get a current license file.',
      wrong_product: 'This license belongs to a different product.',
      check_failed: 'The license could not be checked. Restart the app and try again.',
    },
  },
  de: {
    title: 'Niervon aktivieren',
    subtitle:
      'Wählen Sie die erhaltene Lizenzdatei aus, um die App freizuschalten. Die Datei wird auf diesem Gerät geprüft, eine Internetverbindung ist nicht nötig.',
    choose: 'Lizenzdatei wählen',
    busy: 'Lizenz wird geprüft',
    hint: 'Ihre Lizenz ist eine JSON-Datei, die DAHGAN nach dem Kauf ausstellt.',
    getLicense: 'Lizenz erhalten',
    privacy: 'Die Datei bleibt auf diesem Computer und wird bei jedem Start erneut geprüft.',
    errors: {
      no_license: 'Keine Lizenzdatei gefunden. Wählen Sie die erhaltene Datei aus.',
      file_unreadable: 'Die Datei konnte nicht gelesen werden. Versuchen Sie es erneut oder nutzen Sie die Originaldatei.',
      invalid_format: 'Diese Datei ist keine gültige Niervon-Lizenz.',
      invalid_signature: 'Die Lizenzsignatur ist ungültig. Nutzen Sie die Originaldatei von DAHGAN.',
      invalid_expiry: 'Das Ablaufdatum der Lizenz ist ungültig.',
      expired: 'Diese Lizenz ist abgelaufen. Bitte besorgen Sie eine aktuelle Lizenzdatei.',
      wrong_product: 'Diese Lizenz gehört zu einem anderen Produkt.',
      check_failed: 'Die Lizenz konnte nicht geprüft werden. Starten Sie die App neu.',
    },
  },
  fa: {
    title: 'فعال‌سازی Niervon',
    subtitle:
      'برای باز کردن برنامه، فایل لایسنسی را که دریافت کرده‌اید انتخاب کنید. بررسی فایل روی همین دستگاه انجام می‌شود و به اینترنت نیاز ندارد.',
    choose: 'انتخاب فایل لایسنس',
    busy: 'در حال بررسی لایسنس',
    hint: 'فایل لایسنس یک فایل JSON است که پس از خرید از طرف DAHGAN صادر می‌شود.',
    getLicense: 'دریافت لایسنس',
    privacy: 'فایل روی همین رایانه ذخیره می‌شود و در هر اجرا دوباره بررسی می‌گردد.',
    errors: {
      no_license: 'فایل لایسنسی پیدا نشد. فایلی را که دریافت کرده‌اید انتخاب کنید.',
      file_unreadable: 'فایل انتخاب‌شده خوانده نشد. دوباره تلاش کنید یا از فایل اصلی استفاده کنید.',
      invalid_format: 'این فایل لایسنس معتبر Niervon نیست.',
      invalid_signature: 'امضای لایسنس معتبر نیست. از فایل اصلی DAHGAN استفاده کنید.',
      invalid_expiry: 'تاریخ انقضای لایسنس معتبر نیست.',
      expired: 'این لایسنس منقضی شده است. لطفا فایل لایسنس جدید دریافت کنید.',
      wrong_product: 'این لایسنس متعلق به محصول دیگری است.',
      check_failed: 'بررسی لایسنس انجام نشد. برنامه را دوباره اجرا کنید.',
    },
  },
}

export function LicenseScreen({
  initialStatus,
  onActivated,
}: {
  initialStatus: LicenseStatus
  onActivated: (status: LicenseStatus) => void
}) {
  const storeLanguage = useStore((state) => state.language)
  const [language, setLanguage] = React.useState<Lang>(() => normalizeLang(storeLanguage))
  const [status, setStatus] = React.useState<LicenseStatus>(initialStatus)
  const [busy, setBusy] = React.useState(false)
  const copy = COPY[language]
  const dir = dirFor(language)

  React.useEffect(() => {
    document.documentElement.lang = language
    document.documentElement.dir = dir
  }, [language, dir])

  const changeLanguage = (next: Lang) => {
    setLanguage(next)
    // Best effort: remember the choice for the unlocked app too.
    useStore.getState().setLanguage(next)
  }

  const chooseFile = async () => {
    if (busy) return
    setBusy(true)
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [{ name: 'License', extensions: ['json', 'lic'] }],
      })
      if (typeof selected !== 'string') {
        return
      }
      const result = await activateLicense(selected)
      if (result.licensed) {
        onActivated(result)
      } else {
        setStatus(result)
      }
    } catch (error) {
      console.error('License activation failed:', error)
      setStatus({ licensed: false, reason: 'file_unreadable', license: null })
    } finally {
      setBusy(false)
    }
  }

  const openStore = () => {
    openUrl('https://dahgan.com').catch(() => {
      window.open('https://dahgan.com', '_blank')
    })
  }

  const reason = status.reason
  const message = reason && reason !== 'no_license' ? copy.errors[reason] ?? copy.errors.check_failed : null

  return (
    <div className="min-h-screen bg-background text-foreground flex items-center justify-center p-6" dir={dir}>
      <div className="w-full max-w-xl">
        <div className="mb-3 flex items-center justify-end gap-1" aria-label="Language">
          {LANGUAGES.map((option) => (
            <button
              key={option.value}
              type="button"
              onClick={() => changeLanguage(option.value)}
              aria-pressed={language === option.value}
              className={
                'rounded-md px-2.5 py-1 text-xs transition-colors ' +
                (language === option.value
                  ? 'bg-primary/15 text-primary font-medium'
                  : 'text-muted-foreground hover:text-foreground')
              }
            >
              {option.label}
            </button>
          ))}
        </div>

        <Card className="shadow-2xl">
          <CardContent className="p-8 space-y-6">
            <div className="flex items-center gap-4">
              <img src="/logo.png" alt="Niervon" className="h-16 w-16 rounded-2xl object-contain" />
              <div className="space-y-1">
                <p className="text-xs uppercase tracking-[0.25em] text-muted-foreground">Niervon</p>
                <h1 className="text-2xl font-bold tracking-tight">{copy.title}</h1>
              </div>
            </div>

            <p className="text-sm leading-6 text-muted-foreground">{copy.subtitle}</p>

            {message && (
              <div className="rounded-lg border border-destructive/30 bg-destructive/10 px-4 py-3 text-sm text-destructive">
                {message}
              </div>
            )}

            <Button size="lg" className="w-full" onClick={chooseFile} disabled={busy}>
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <FileUp className="h-4 w-4" />}
              {busy ? copy.busy : copy.choose}
            </Button>

            <div className="flex items-center gap-3">
              <Separator className="flex-1" />
              <span className="text-xs text-muted-foreground">{copy.hint}</span>
              <Separator className="flex-1" />
            </div>

            <div className="flex flex-col items-center gap-3 text-center">
              <button
                type="button"
                onClick={openStore}
                className="text-sm font-medium text-primary hover:underline"
              >
                {copy.getLicense}
              </button>
              <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
                <ShieldCheck className="h-3.5 w-3.5" />
                {copy.privacy}
              </p>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
