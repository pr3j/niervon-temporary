import * as React from 'react'

export type SidebarMode = 'icons' | 'labels' | 'full'

export const SIDEBAR_WIDTH: Record<SidebarMode, number> = {
  icons: 64,
  labels: 192,
  full: 256,
}

// Narrow windows show icons only, medium windows show the tab names only,
// wide windows show icons and names together.
function modeForWidth(width: number): SidebarMode {
  if (width >= 1360) return 'full'
  if (width >= 960) return 'labels'
  return 'icons'
}

export function useWindowWidth(): number {
  const [width, setWidth] = React.useState(() =>
    typeof window === 'undefined' ? 1440 : window.innerWidth
  )
  React.useEffect(() => {
    const onResize = () => setWidth(window.innerWidth)
    window.addEventListener('resize', onResize)
    onResize()
    return () => window.removeEventListener('resize', onResize)
  }, [])
  return width
}

/** Resolves the sidebar presentation for the current window width. */
export function useSidebarMode(collapsed: boolean): SidebarMode {
  const width = useWindowWidth()
  return collapsed ? 'icons' : modeForWidth(width)
}
