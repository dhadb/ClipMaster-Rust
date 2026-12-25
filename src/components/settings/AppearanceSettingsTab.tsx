import React from 'react'
import { Check } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import type { AccentSetting, Settings } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { accentPalettes, themeList } from '@/lib/theme'
import { Button } from '@/components/ui/button'
import { Slider } from '@/components/ui/slider'
import { Switch } from '@/components/ui/switch'
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const AppearanceSettingsTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const tx = useTx()

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock title={tx('主题与强调色', 'Theme & Accent')}>
        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('应用主题', 'App theme')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '8 套适配桌面微光与对比度校准的主题',
                '8 calibrated studio themes with light & dark support',
              )}
            </div>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
            {themeList.map((th) => {
              const active = settings.theme === th.id
              return (
                <button
                  key={th.id}
                  type="button"
                  onClick={() => patch({ theme: th.id })}
                  className={cn(
                    'group rounded-lg border p-2 text-left transition-all',
                    active
                      ? 'border-primary bg-primary/[0.08] ring-1 ring-primary/40'
                      : 'border-border bg-foreground/[0.02] hover:border-border-strong hover:bg-foreground/[0.04]',
                  )}
                >
                  {/* Mini desktop preview */}
                  <div
                    className="relative mb-2 flex h-11 overflow-hidden rounded-md border border-white/10 p-1 gap-1"
                    style={{ background: th.swatches[0] }}
                  >
                    <div
                      className="w-3.5 rounded-[3px] opacity-80"
                      style={{ background: th.swatches[1] }}
                    />
                    <div
                      className="flex-1 rounded-[3px] p-1 flex flex-col justify-between"
                      style={{ background: th.swatches[1] }}
                    >
                      <div
                        className="h-1 w-8 rounded-full opacity-35"
                        style={{ background: th.swatches[2] }}
                      />
                      <div
                        className="h-1.5 w-6 rounded-full"
                        style={{ background: th.swatches[2] }}
                      />
                    </div>
                    {active && (
                      <span className="absolute right-1 top-1 flex h-4 w-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow">
                        <Check className="h-2.5 w-2.5" strokeWidth={2.75} />
                      </span>
                    )}
                  </div>
                  <div className="truncate text-[11.5px] font-medium text-foreground">
                    {tx(th.nameZh, th.nameEn)}
                  </div>
                </button>
              )
            })}
          </div>
        </div>

        <SettingRow
          title={tx('强调色覆盖', 'Accent color')}
          description={tx(
            '默认跟随主题，也可指定独立的全局强调色',
            'Follow theme default or pick a custom accent',
          )}
        >
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant={settings.accentColor === 'theme' ? 'primary' : 'outline'}
              size="xs"
              onClick={() => patch({ accentColor: 'theme' })}
            >
              {tx('跟随主题', 'Theme')}
            </Button>
            {(Object.keys(accentPalettes) as Array<Exclude<AccentSetting, 'theme'>>).map((key) => {
              const p = accentPalettes[key]
              const active = settings.accentColor === key
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => patch({ accentColor: key })}
                  title={tx(p.nameZh, p.nameEn)}
                  className={cn(
                    'flex h-6 w-6 items-center justify-center rounded-full transition-transform',
                    active
                      ? 'scale-110 ring-2 ring-foreground ring-offset-2 ring-offset-background'
                      : 'hover:scale-105',
                  )}
                  style={{ background: p.primary }}
                >
                  {active && <Check className="h-3 w-3 text-white" strokeWidth={2.75} />}
                </button>
              )
            })}
          </div>
        </SettingRow>
      </SectionBlock>

      <SectionBlock title={tx('材质与排版', 'Material & Layout')}>
        <SettingRow
          title={tx('Windows 11 云母 / 亚克力磨砂特效', 'Windows 11 Mica / Acrylic backdrop')}
          description={tx(
            '启用系统级窗口模糊质感（支持即时开关）',
            'System-level translucent backdrop material',
          )}
        >
          <Switch
            checked={settings.vibrancyEnabled}
            onCheckedChange={(v) => patch({ vibrancyEnabled: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('列表密度', 'List density')}
          description={tx(
            '调整历史记录条目的纵向间距与预览行数',
            'Control row padding and preview lines',
          )}
        >
          <div className="inline-flex rounded-lg border border-border bg-foreground/[0.03] p-0.5">
            {(['compact', 'normal', 'comfortable'] as const).map((d) => (
              <button
                key={d}
                type="button"
                onClick={() => patch({ listDensity: d })}
                className={cn(
                  'rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors',
                  settings.listDensity === d
                    ? 'bg-elevated text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {d === 'compact'
                  ? tx('紧凑', 'Compact')
                  : d === 'normal'
                    ? tx('标准', 'Normal')
                    : tx('舒适', 'Comfortable')}
              </button>
            ))}
          </div>
        </SettingRow>

        <SettingRow title={tx('窗口不透明度', 'Window opacity')}>
          <div className="flex w-52 items-center gap-3">
            <Slider
              min={0.75}
              max={1}
              step={0.01}
              value={[settings.opacity]}
              onValueChange={([v]) => patch({ opacity: v })}
            />
            <span className="w-10 text-right text-[12px] tabular-nums text-muted-foreground">
              {Math.round(settings.opacity * 100)}%
            </span>
          </div>
        </SettingRow>

        <SettingRow title={tx('基础字号', 'Base font size')}>
          <div className="flex w-52 items-center gap-3">
            <Slider
              min={12}
              max={17}
              step={1}
              value={[settings.fontSize]}
              onValueChange={([v]) => patch({ fontSize: v })}
            />
            <span className="w-10 text-right text-[12px] tabular-nums text-muted-foreground">
              {settings.fontSize}px
            </span>
          </div>
        </SettingRow>
      </SectionBlock>
    </div>
  )
}

export default AppearanceSettingsTab
