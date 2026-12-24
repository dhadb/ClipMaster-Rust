import React, { useMemo } from 'react'
import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts'
import { Database, Layers, ShieldCheck } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { formatBytes, typeMeta } from '@/lib/typeMeta'
import { Badge } from '@/components/ui/badge'

const StatsPanel: React.FC = () => {
  const history = useClipboardStore((s) => s.history)
  const privacy = useClipboardStore((s) => s.privacy)
  const storageHealth = useClipboardStore((s) => s.storageHealth)
  const { t, typeLabel } = useI18n()
  const tx = useTx()

  const stats = useMemo(() => {
    const byType = new Map<string, number>()
    const byHour = new Array<number>(24).fill(0)
    const byApp = new Map<string, number>()
    let totalCopies = 0
    let favs = 0
    let pins = 0

    for (const item of history) {
      byType.set(item.type, (byType.get(item.type) || 0) + 1)
      const h = new Date(item.timestamp).getHours()
      byHour[h] += 1
      if (item.workspace) {
        byApp.set(item.workspace, (byApp.get(item.workspace) || 0) + 1)
      }
      totalCopies += item.copyCount || 1
      if (item.favorited) favs++
      if (item.pinned) pins++
    }

    const hourlyData = byHour.map((count, hour) => ({
      hour: `${String(hour).padStart(2, '0')}:00`,
      label: hour % 4 === 0 ? `${hour}h` : '',
      count,
    }))

    const topTypes = [...byType.entries()].sort((a, b) => b[1] - a[1]).slice(0, 7)
    const topApps = [...byApp.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6)

    return { topTypes, topApps, hourlyData, totalCopies, favs, pins }
  }, [history])

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[920px] px-8 py-7 space-y-6 animate-in fade-in-0 duration-200">
        {/* Editorial Header */}
        <header className="space-y-1">
          <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
            {t('nav.stats')}
          </h1>
          <p className="text-[12.5px] text-muted-foreground">
            {tx(
              '所有统计均在本地实时计算，零云端遥测',
              'Computed locally in real time with zero cloud telemetry',
            )}
          </p>
        </header>

        {/* Clean Hairline KPI Strip */}
        <div className="grid grid-cols-2 lg:grid-cols-4 divide-y lg:divide-y-0 lg:divide-x divide-border rounded-xl border border-border bg-surface/50">
          {[
            { label: tx('历史总条目', 'Total Items'), value: history.length },
            { label: tx('累计复制次数', 'Total Copies'), value: stats.totalCopies },
            {
              label: tx('收藏 / 置顶', 'Favorites / Pinned'),
              value: `${stats.favs} / ${stats.pins}`,
            },
            {
              label: tx('今日隐私拦截', 'Blocked Today'),
              value: privacy.protectedToday,
              accent: 'text-success',
            },
          ].map((kpi) => (
            <div key={kpi.label} className="px-5 py-4">
              <div className="text-[11.5px] font-medium text-muted-foreground">{kpi.label}</div>
              <div
                className={`mt-1 text-[24px] font-bold tracking-tight tabular-nums ${kpi.accent ?? 'text-foreground'}`}
              >
                {kpi.value}
              </div>
            </div>
          ))}
        </div>

        {/* Recharts 24-Hour Activity AreaChart */}
        <section className="rounded-xl border border-border bg-surface/50 p-5 space-y-4">
          <div className="flex items-center justify-between gap-2">
            <div>
              <h2 className="text-[13.5px] font-semibold text-foreground">
                {tx('24 小时活跃曲线', '24-Hour Activity')}
              </h2>
              <p className="text-[11.5px] text-muted-foreground">
                {tx('按最近复制时间分布', 'Distribution by latest copy timestamp')}
              </p>
            </div>
          </div>

          <div className="h-[180px] w-full">
            <ResponsiveContainer width="100%" height="100%">
              <AreaChart
                data={stats.hourlyData}
                margin={{ top: 8, right: 6, left: -24, bottom: 0 }}
              >
                <defs>
                  <linearGradient id="clipActivityFill" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="5%" stopColor="hsl(var(--primary))" stopOpacity={0.35} />
                    <stop offset="95%" stopColor="hsl(var(--primary))" stopOpacity={0.01} />
                  </linearGradient>
                </defs>
                <CartesianGrid stroke="hsl(var(--border))" strokeDasharray="3 3" vertical={false} />
                <XAxis
                  dataKey="hour"
                  tickFormatter={(v, i) => (i % 4 === 0 ? `${i}h` : '')}
                  tick={{ fill: 'hsl(var(--muted-foreground))', fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                />
                <YAxis
                  allowDecimals={false}
                  tick={{ fill: 'hsl(var(--muted-foreground))', fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                />
                <Tooltip
                  cursor={{ stroke: 'hsl(var(--border-strong))', strokeWidth: 1 }}
                  content={({ active, payload }) => {
                    if (!active || !payload?.length) return null
                    const row = payload[0].payload as { hour: string; count: number }
                    return (
                      <div className="rounded-lg border border-border-strong bg-popover/95 px-2.5 py-1.5 text-[11.5px] shadow-lg backdrop-blur-md">
                        <div className="font-mono text-muted-foreground">{row.hour}</div>
                        <div className="font-semibold text-foreground tabular-nums">
                          {row.count} {tx('条记录', 'items')}
                        </div>
                      </div>
                    )
                  }}
                />
                <Area
                  type="monotone"
                  dataKey="count"
                  stroke="hsl(var(--primary))"
                  strokeWidth={2}
                  fill="url(#clipActivityFill)"
                  activeDot={{
                    r: 4,
                    fill: 'hsl(var(--primary))',
                    stroke: 'hsl(var(--background))',
                    strokeWidth: 2,
                  }}
                />
              </AreaChart>
            </ResponsiveContainer>
          </div>
        </section>

        {/* Breakdown Row */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {/* Content Types */}
          <section className="rounded-xl border border-border bg-surface/50 p-5 space-y-3.5">
            <h2 className="text-[13.5px] font-semibold text-foreground">
              {tx('内容类型分布', 'Content Types')}
            </h2>
            {stats.topTypes.length === 0 ? (
              <p className="text-[12px] text-muted-foreground">{tx('暂无记录', 'No items yet')}</p>
            ) : (
              <div className="space-y-3">
                {stats.topTypes.map(([type, count]) => {
                  const pct = history.length ? Math.round((count / history.length) * 100) : 0
                  const meta = typeMeta(type)
                  return (
                    <div key={type} className="space-y-1.5">
                      <div className="flex items-center justify-between text-[12px]">
                        <span className="flex items-center gap-2 font-medium text-foreground">
                          <meta.Icon className="h-3.5 w-3.5" style={{ color: meta.color }} />
                          <span>{typeLabel(type)}</span>
                        </span>
                        <span className="tabular-nums text-muted-foreground">
                          {count} ({pct}%)
                        </span>
                      </div>
                      <div className="h-1.5 overflow-hidden rounded-full bg-foreground/[0.06]">
                        <div
                          className="h-full rounded-full transition-all"
                          style={{ width: `${pct}%`, background: meta.color }}
                        />
                      </div>
                    </div>
                  )
                })}
              </div>
            )}
          </section>

          {/* Top Workspaces & Local Storage */}
          <section className="rounded-xl border border-border bg-surface/50 p-5 flex flex-col justify-between gap-5">
            <div className="space-y-3">
              <h2 className="flex items-center gap-2 text-[13.5px] font-semibold text-foreground">
                <Layers className="h-4 w-4 text-primary" />
                <span>{tx('高频来源工作区', 'Top Workspaces')}</span>
              </h2>
              {stats.topApps.length === 0 ? (
                <p className="text-[12px] text-muted-foreground">
                  {tx('暂无工作区记录', 'No workspace activity yet')}
                </p>
              ) : (
                <div className="divide-y divide-border/70">
                  {stats.topApps.map(([app, count]) => (
                    <div key={app} className="flex items-center justify-between py-2 text-[12.5px]">
                      <span className="truncate text-foreground/90">{app}</span>
                      <Badge variant="subtle">{count}</Badge>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {storageHealth && (
              <div className="border-t border-border pt-4 space-y-2 text-[12px]">
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-1.5 font-medium text-foreground">
                    <Database className="h-3.5 w-3.5 text-success" />
                    <span>{tx('SQLite WAL 加密库', 'Encrypted SQLite WAL')}</span>
                  </span>
                  <span className="inline-flex items-center gap-1 text-[11px] font-medium text-success">
                    <ShieldCheck className="h-3.5 w-3.5" />
                    <span>
                      {storageHealth.encryption === 'encrypted'
                        ? 'AES-256-GCM'
                        : tx('明文', 'Plain')}
                    </span>
                  </span>
                </div>
                <div className="flex items-center justify-between text-muted-foreground">
                  <span>{tx('数据库大小', 'Database size')}</span>
                  <span className="tabular-nums text-foreground">
                    {formatBytes(storageHealth.dbSizeBytes)}
                  </span>
                </div>
                <div className="flex items-center justify-between text-muted-foreground">
                  <span>{tx('图片加密缓存', 'Image cache')}</span>
                  <span className="tabular-nums text-foreground">
                    {storageHealth.imagesCount} · {formatBytes(storageHealth.imagesSizeBytes)}
                  </span>
                </div>
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  )
}

export default StatsPanel
