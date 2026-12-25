import * as React from 'react'
import { Slot } from '@radix-ui/react-slot'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from '@/lib/cn'

const buttonVariants = cva(
  'inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-md text-[12.5px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/60 disabled:pointer-events-none disabled:opacity-45 select-none',
  {
    variants: {
      variant: {
        default:
          'bg-secondary text-secondary-foreground border border-border-strong/60 hover:bg-accent hover:text-accent-foreground',
        primary:
          'bg-primary text-primary-foreground shadow-sm hover:brightness-110 active:brightness-95',
        secondary:
          'bg-secondary/80 text-secondary-foreground border border-border hover:bg-secondary',
        ghost: 'text-muted-foreground hover:bg-foreground/[0.06] hover:text-foreground',
        outline:
          'border border-border-strong/70 bg-transparent text-foreground hover:bg-foreground/[0.05]',
        destructive:
          'bg-destructive/15 text-destructive border border-destructive/30 hover:bg-destructive hover:text-destructive-foreground',
      },
      size: {
        xs: 'h-6 px-2 text-[11px] rounded-[5px]',
        sm: 'h-7 px-2.5 text-[12px] rounded-md',
        default: 'h-8 px-3 text-[12.5px]',
        icon: 'h-8 w-8 p-0',
        'icon-sm': 'h-7 w-7 p-0',
        'icon-xs': 'h-6 w-6 p-0 rounded-[5px]',
      },
    },
    defaultVariants: {
      variant: 'default',
      size: 'default',
    },
  },
)

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof buttonVariants> {
  asChild?: boolean
}

const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, ...props }, ref) => {
    const Comp = asChild ? Slot : 'button'
    return (
      <Comp ref={ref} className={cn(buttonVariants({ variant, size, className }))} {...props} />
    )
  },
)
Button.displayName = 'Button'

// Exporting the cva variants alongside the component is the standard shadcn
// pattern consumers rely on to compose styles; the Fast Refresh limitation on
// this leaf primitive is acceptable, so the rule is a false positive here.
// eslint-disable-next-line react-refresh/only-export-components
export { Button, buttonVariants }
