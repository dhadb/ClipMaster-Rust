import * as React from 'react'
import * as RadixTooltip from '@radix-ui/react-tooltip'
import { cn } from '@v2/lib/cn'

export const TooltipProvider = RadixTooltip.Provider
export const Tooltip = RadixTooltip.Root
export const TooltipTrigger = RadixTooltip.Trigger

export const TooltipContent = React.forwardRef<
  React.ElementRef<typeof RadixTooltip.Content>,
  React.ComponentPropsWithoutRef<typeof RadixTooltip.Content>
>(({ className, sideOffset = 6, ...props }, ref) => (
  <RadixTooltip.Portal>
    <RadixTooltip.Content
      ref={ref}
      sideOffset={sideOffset}
      className={cn(
        'z-50 flex items-center gap-1.5 rounded-md border border-border-strong bg-popover/95 px-2 py-1 text-[11px] font-medium text-foreground shadow-md backdrop-blur-md animate-in fade-in-0 zoom-in-95',
        className,
      )}
      {...props}
    />
  </RadixTooltip.Portal>
))
TooltipContent.displayName = 'TooltipContent'

export const ActionTooltip: React.FC<{
  label: string
  shortcut?: string
  side?: 'top' | 'bottom' | 'left' | 'right'
  children: React.ReactElement
}> = ({ label, shortcut, side = 'top', children }) => (
  <Tooltip>
    <TooltipTrigger asChild>{children}</TooltipTrigger>
    <TooltipContent side={side}>
      <span>{label}</span>
      {shortcut && <kbd className="kbd-key">{shortcut}</kbd>}
    </TooltipContent>
  </Tooltip>
)
