import * as React from 'react'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from '@v2/lib/cn'

const badgeVariants = cva(
  'inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] font-medium leading-none transition-colors whitespace-nowrap',
  {
    variants: {
      variant: {
        default: 'bg-secondary text-secondary-foreground',
        secondary: 'bg-foreground/[0.06] text-muted-foreground',
        outline: 'border border-border text-muted-foreground',
        accent: 'bg-primary/15 text-primary',
        subtle: 'bg-foreground/[0.045] text-muted-foreground tabular-nums',
        success: 'bg-success/15 text-success',
        warning: 'bg-warning/15 text-warning',
      },
    },
    defaultVariants: {
      variant: 'default',
    },
  },
)

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement>, VariantProps<typeof badgeVariants> {}

function Badge({ className, variant, ...props }: BadgeProps) {
  return <span className={cn(badgeVariants({ variant }), className)} {...props} />
}

export { Badge, badgeVariants }
