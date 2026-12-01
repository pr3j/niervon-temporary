'use client'
import * as React from 'react'

export interface SwitchProps extends React.InputHTMLAttributes<HTMLInputElement> {
  label?: string
}

const Switch = React.forwardRef<HTMLInputElement, SwitchProps>(
  ({ label, id, ...props }, ref) => {
    const switchId = id || label?.toLowerCase().replace(/\s+/g, '-')

    return (
      <label className="flex items-center gap-3 cursor-pointer">
        {/* Track colors come from has-[:checked] (not peer-): the track is the
            input's PARENT, so peer-checked can never reach it. Without a track
            background the white knob vanished on light theme. */}
        <div className="relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors focus-ring bg-input border border-border has-[:checked]:bg-primary has-[:checked]:border-primary">
          <input
            ref={ref}
            type="checkbox"
            id={switchId}
            className="sr-only peer"
            {...props}
          />
          <div className="pointer-events-none relative inline-flex h-4 w-4 translate-x-1 transform rounded-full bg-white shadow-lg ring-1 ring-black/10 transition-transform peer-checked:translate-x-5 peer-checked:border-none" />
        </div>
        {label && <span className="text-sm font-medium">{label}</span>}
      </label>
    )
  }
)
Switch.displayName = 'Switch'

export { Switch }