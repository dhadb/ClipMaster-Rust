import React from 'react'
import { cn } from '@/lib/cn'

export const SettingRow: React.FC<{
  title: React.ReactNode
  description?: React.ReactNode
  children: React.ReactNode
  className?: string
}> = ({ title, description, children, className }) => (
  <div className={cn('flex items-center justify-between gap-6 px-4 py-3.5', className)}>
    <div className="min-w-0">
      <div className="text-[13px] font-medium text-foreground">{title}</div>
      {description && (
        <div className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
          {description}
        </div>
      )}
    </div>
    <div className="flex items-center gap-2.5 shrink-0">{children}</div>
  </div>
)

export const SectionBlock: React.FC<{ title: React.ReactNode; children: React.ReactNode }> = ({
  title,
  children,
}) => (
  <section className="space-y-2">
    <h2 className="px-0.5 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
      {title}
    </h2>
    <div className="divide-y divide-border overflow-hidden rounded-xl border border-border bg-surface/45">
      {children}
    </div>
  </section>
)
