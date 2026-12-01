'use client'
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/Card'
import { AboutCard } from '@/components/AboutCard'
import { useStore } from '@/store'
import { t } from '@/i18n/dict'

export function Help() {
  const language = useStore((s) => s.language)

  const shortcuts = [
    ['Ctrl/⌘ + K', t(language, 'help.shortcutPalette')],
    ['Esc', t(language, 'help.shortcutClose')],
    ['↑ / ↓ + Enter', t(language, 'help.shortcutNavigate')],
  ]

  const concepts = [
    ['help.c1t', 'help.c1b'],
    ['help.c2t', 'help.c2b'],
    ['help.c3t', 'help.c3b'],
    ['help.c4t', 'help.c4b'],
  ]

  return (
    <div className="space-y-6 animate-in max-w-3xl">
      <div>
        <h1 className="text-3xl font-bold tracking-tight">{t(language, 'help.title')}</h1>
        <p className="text-muted-foreground mt-1">{t(language, 'help.sub')}</p>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>{t(language, 'help.shortcuts')}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2">
          {shortcuts.map(([keys, desc]) => (
            <div key={keys} className="flex items-center gap-3 text-sm">
              <kbd className="px-2 py-1 rounded bg-muted font-mono text-xs shrink-0" dir="ltr">{keys}</kbd>
              <span className="text-muted-foreground">{desc}</span>
            </div>
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t(language, 'help.dataTitle')}</CardTitle>
          <CardDescription>{t(language, 'help.dataDesc')}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-2 text-sm text-muted-foreground">
          <p>{t(language, 'help.dataBody1')}</p>
          <p>{t(language, 'help.dataBody2')}</p>
          <p>{t(language, 'help.dataBody3')}</p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t(language, 'help.concepts')}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2 text-sm text-muted-foreground">
          {concepts.map(([title, body]) => (
            <p key={title}>
              <span className="text-foreground font-medium">{t(language, title)}</span> {t(language, body)}
            </p>
          ))}
        </CardContent>
      </Card>

      <AboutCard />
    </div>
  )
}
