import React, { useMemo } from 'react'
import { BarChart3, Clock, Database, Heart, Layers, Pin, Shield } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { formatBytes } from '../utils/search'
import { useI18n } from '../i18n'

const StatsPanel: React.FC = () => {
  const history = useClipboardStore((s) => s.history)
  const privacy = useClipboardStore((s) => s.privacy)
  const storageHealth = useClipboardStore((s) => s.storageHealth)
  const { typeLabel } = useI18n()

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

    const topTypes = [...byType.entries()].sort((a, b) => b[1] - a[1]).slice(0, 7)
    const topApps = [...byApp.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6)
    const maxHour = Math.max(1, ...byHour)

    return { topTypes, topApps, byHour, maxHour, totalCopies, favs, pins }
  }, [history])

  return (
    <div className="h-full overflow-y-auto p-5 space-y-5">
      <div>
        <h2 className="text-[16px] font-semibold" style={{ color: 'var(--text-primary)' }}>
          使用洞察与存储统计
        </h2>
        <p className="text-[12px] mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
          所有统计均在本地实时计算，零云端遥测
        </p>
      </div>

      {/* KPI Cards */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
        {[
          { label: '历史总条目', value: history.length, icon: BarChart3, color: 'var(--color-primary-light)' },
          { label: '累计复制次数', value: stats.totalCopies, icon: Clock, color: 'var(--type-link)' },
          { label: '收藏 / 置顶', value: `${stats.favs} / ${stats.pins}`, icon: Heart, color: 'var(--color-favorite)' },
          { label: '今日隐私拦截', value: privacy.protectedToday, icon: Shield, color: 'var(--color-success)' },
        ].map((card) => (
          <div
            key={card.label}
            className="p-3.5 rounded-2xl"
            style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
          >
            <div className="flex items-center justify-between">
              <span className="text-[11.5px]" style={{ color: 'var(--text-tertiary)' }}>
                {card.label}
              </span>
              <card.icon size={15} style={{ color: card.color }} />
            </div>
            <div className="text-[22px] font-bold tabular-nums mt-1.5" style={{ color: 'var(--text-primary)' }}>
              {card.value}
            </div>
          </div>
        ))}
      </div>

      {/* 24-Hour Activity Bar Chart */}
      <div
        className="p-4 rounded-2xl space-y-3"
        style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
      >
        <div className="flex items-center justify-between">
          <h3 className="text-[13px] font-semibold" style={{ color: 'var(--text-primary)' }}>
            24 小时活跃分布
          </h3>
          <span className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
            按最近复制时间统计
          </span>
        </div>
        <div className="h-28 flex items-end gap-1 pt-2">
          {stats.byHour.map((val, hour) => {
            const pct = Math.max(6, Math.round((val / stats.maxHour) * 100))
            return (
              <div key={hour} className="flex-1 flex flex-col items-center gap-1 group">
                <div
                  className="w-full rounded-t-md transition-all group-hover:brightness-125"
                  style={{
                    height: `${pct}%`,
                    background:
                      val > 0
                        ? 'linear-gradient(180deg, var(--color-primary-light), var(--color-primary))'
                        : 'color-mix(in srgb, var(--text-tertiary) 16%, transparent)',
                  }}
                  title={`${hour}:00 · ${val} 条`}
                />
                {hour % 4 === 0 && (
                  <span className="text-[9.5px] tabular-nums" style={{ color: 'var(--text-tertiary)' }}>
                    {hour}h
                  </span>
                )}
              </div>
            )
          })}
        </div>
      </div>

      {/* Type Distribution & Top Apps */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
        <div
          className="p-4 rounded-2xl space-y-2.5"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <h3 className="text-[13px] font-semibold" style={{ color: 'var(--text-primary)' }}>
            内容类型分布
          </h3>
          <div className="space-y-2">
            {stats.topTypes.map(([type, count]) => {
              const pct = history.length ? Math.round((count / history.length) * 100) : 0
              return (
                <div key={type} className="space-y-1">
                  <div className="flex justify-between text-[11.5px]">
                    <span style={{ color: 'var(--text-secondary)' }}>{typeLabel(type)}</span>
                    <span className="tabular-nums" style={{ color: 'var(--text-tertiary)' }}>
                      {count} ({pct}%)
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full overflow-hidden" style={{ background: 'var(--bg-input)' }}>
                    <div
                      className="h-full rounded-full"
                      style={{ width: `${pct}%`, background: 'var(--color-primary)' }}
                    />
                  </div>
                </div>
              )
            })}
          </div>
        </div>

        <div
          className="p-4 rounded-2xl space-y-3"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <h3 className="text-[13px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--text-primary)' }}>
            <Layers size={14} style={{ color: 'var(--color-primary-light)' }} />
            高频来源工作区
          </h3>
          <div className="space-y-2">
            {stats.topApps.length === 0 ? (
              <div className="text-[12px]" style={{ color: 'var(--text-tertiary)' }}>
                暂无工作区记录
              </div>
            ) : (
              stats.topApps.map(([app, count]) => (
                <div key={app} className="flex items-center justify-between text-[12px]">
                  <span className="truncate" style={{ color: 'var(--text-secondary)' }}>
                    {app}
                  </span>
                  <span
                    className="px-2 py-0.5 rounded-md text-[11px] font-semibold tabular-nums"
                    style={{ background: 'var(--bg-elevated)', color: 'var(--text-primary)' }}
                  >
                    {count}
                  </span>
                </div>
              ))
            )}
          </div>

          {storageHealth && (
            <div
              className="pt-3 mt-2 text-[11px] space-y-1"
              style={{ borderTop: '1px solid var(--border-divider)', color: 'var(--text-tertiary)' }}
            >
              <div className="flex items-center gap-1.5 font-medium" style={{ color: 'var(--text-secondary)' }}>
                <Database size={12.5} style={{ color: 'var(--color-success)' }} />
                <span>SQLite WAL 加密库：{formatBytes(storageHealth.dbSizeBytes)}</span>
              </div>
              <div>
                图片加密缓存：{storageHealth.imagesCount} 张（{formatBytes(storageHealth.imagesSizeBytes)}）
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

export default StatsPanel
