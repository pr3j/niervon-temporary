'use client'
import { Outlet } from 'react-router-dom'
import { Sidebar } from '@/components/layout/Sidebar'
import { Header } from '@/components/layout/Header'
import { useStore } from '@/store'
import { useSidebarMode, SIDEBAR_WIDTH } from '@/hooks/useSidebarMode'
import { TooltipProvider } from '@/components/ui/Tooltip'

export function Layout() {
  const { sidebarOpen } = useStore()
  const mode = useSidebarMode(!sidebarOpen)

  return (
    <TooltipProvider>
      <div className="min-h-screen bg-background">
        <Sidebar mode={mode} onToggle={() => useStore.getState().toggleSidebar()} />
        <div
          className="transition-[margin-left] duration-300"
          style={{ marginInlineStart: SIDEBAR_WIDTH[mode] }}
        >
          <Header />
          <main className="pt-6 pb-8 px-4 md:px-6 lg:px-8">
            <Outlet />
          </main>
        </div>
      </div>
    </TooltipProvider>
  )
}
