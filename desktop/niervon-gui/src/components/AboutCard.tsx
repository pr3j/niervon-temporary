'use client'
import * as React from 'react'
import { openUrl } from '@tauri-apps/plugin-opener'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { Separator } from '@/components/ui/Separator'
import { getReleaseInfo, type ReleaseInfo } from '@/api'
import { localeFor, t } from '@/i18n/dict'
import { useStore } from '@/store'

function formatReleaseDate(iso: string | undefined, language: string): string {
  if (!iso) return ''
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return new Intl.DateTimeFormat(localeFor(language), {
    year: 'numeric',
    month: 'long',
    day: 'numeric',
  }).format(date)
}

function ExternalLink({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <a
      href={href}
      onClick={(event) => {
        event.preventDefault()
        openUrl(href).catch(() => {
          window.open(href, '_blank')
        })
      }}
      className="text-primary hover:underline"
    >
      {children}
    </a>
  )
}

export function AboutCard() {
  const language = useStore((state) => state.language)
  const [release, setRelease] = React.useState<ReleaseInfo | null>(null)

  React.useEffect(() => {
    let cancelled = false
    getReleaseInfo()
      .then((info) => {
        if (!cancelled) setRelease(info)
      })
      .catch((error) => console.error('Failed to read release info:', error))
    return () => {
      cancelled = true
    }
  }, [])

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t(language, 'about.title')}</CardTitle>
        <CardDescription>{t(language, 'about.subtitle')}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-5">
        <div className="flex items-center gap-4">
          <img src="/logo.png" alt="Niervon" className="h-16 w-16 rounded-2xl object-contain" />
          <div className="space-y-1">
            <p className="text-xl font-bold">Niervon</p>
            <p className="text-sm text-muted-foreground">{t(language, 'about.tagline')}</p>
          </div>
        </div>

        <p className="text-sm leading-6 text-muted-foreground">{t(language, 'about.description')}</p>

        <Separator />

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4 text-sm">
          <div>
            <p className="text-muted-foreground">{t(language, 'about.version')}</p>
            <p className="font-mono" dir="ltr">{release?.version ?? ''}</p>
          </div>
          <div>
            <p className="text-muted-foreground">{t(language, 'about.firstPublished')}</p>
            <p>{formatReleaseDate(release?.first_published, language)}</p>
          </div>
          <div>
            <p className="text-muted-foreground">{t(language, 'about.lastUpdated')}</p>
            <p>{formatReleaseDate(release?.last_updated, language)}</p>
          </div>
        </div>

        <Separator />

        <p className="text-sm text-muted-foreground">
          {t(language, 'about.developedBy')} Mohsen Jafari (
          <ExternalLink href="https://mh3n.com">mh3n.com</ExternalLink>) {t(language, 'about.from')} DAHGAN (
          <ExternalLink href="https://dahgan.com">dahgan.com</ExternalLink>).
        </p>
      </CardContent>
    </Card>
  )
}
