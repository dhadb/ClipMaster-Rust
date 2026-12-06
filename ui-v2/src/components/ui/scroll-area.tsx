import * as React from 'react'
import * as RadixScrollArea from '@radix-ui/react-scroll-area'
import { cn } from '@v2/lib/cn'

export const ScrollArea = React.forwardRef<
  React.ElementRef<typeof RadixScrollArea.Root>,
  React.ComponentPropsWithoutRef<typeof RadixScrollArea.Root>
>(({ className, children, ...props }, ref) => (
  <RadixScrollArea.Root ref={ref} className={cn('relative overflow-hidden', className)} {...props}>
    <RadixScrollArea.Viewport className="h-full w-full rounded-[inherit]">{children}</RadixScrollArea.Viewport>
    <RadixScrollArea.Scrollbar
      orientation="vertical"
      className="flex w-2 touch-none select-none p-0.5 transition-colors"
    >
      <RadixScrollArea.Thumb className="relative flex-1 rounded-full bg-muted-foreground/25 hover:bg-muted-foreground/45" />
    </RadixScrollArea.Scrollbar>
    <RadixScrollArea.Corner />
  </RadixScrollArea.Root>
))
ScrollArea.displayName = 'ScrollArea'
