import React from 'react'
import { AlertTriangle } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import type { Settings } from '@/types/clipboard'
import HotkeyRecorder from '@/components/HotkeyRecorder'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const HotkeysSettingsTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const applyHotkeyPreset = useClipboardStore((s) => s.applyHotkeyPreset)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      {hotkeyStatus?.conflictMessage && (
        <div className="flex items-start gap-2.5 rounded-xl border border-warning/35 bg-warning/10 p-3.5 text-[12.5px] text-warning">
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
          <div>
            <div className="font-semibold">{tx('快捷键冲突提示', 'Shortcut conflict')}</div>
            <div className="mt-0.5 opacity-90">{hotkeyStatus.conflictMessage}</div>
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        <button
          type="button"
          onClick={() => {
            void applyHotkeyPreset('coexistence').then(() =>
              notify(
                tx('已切换为备用快捷键 (Alt+Shift+V)', 'Switched to Alt+Shift+V preset'),
                'success',
              ),
            )
          }}
          className={cn(
            'rounded-xl border p-4 text-left transition-colors',
            hotkeyStatus?.isCoexistenceMode
              ? 'border-primary bg-primary/[0.07] ring-1 ring-primary/35'
              : 'border-border bg-surface/45 hover:border-border-strong',
          )}
        >
          <div className="text-[13px] font-semibold text-foreground">
            {tx('备用快捷键组合', 'Coexistence preset')}
          </div>
          <div className="mt-1 font-mono text-[11.5px] text-primary">Alt + Shift + V / F / Del</div>
          <div className="mt-1.5 text-[11.5px] text-muted-foreground">
            {tx(
              '避免与系统或其他剪贴板工具快捷键冲突',
              'Avoids conflicts with Windows Win+V or other tools',
            )}
          </div>
        </button>

        <button
          type="button"
          onClick={() => {
            void applyHotkeyPreset('standard').then((st) => {
              if (st?.conflictMessage) {
                notify(
                  tx(
                    `已切换，但检测到冲突：${st.conflictMessage}`,
                    `Switched with conflict: ${st.conflictMessage}`,
                  ),
                  'warning',
                )
              } else {
                notify(
                  tx('已切换为标准快捷键 (Ctrl+Shift+V)', 'Switched to Ctrl+Shift+V preset'),
                  'success',
                )
              }
            })
          }}
          className={cn(
            'rounded-xl border p-4 text-left transition-colors',
            hotkeyStatus && !hotkeyStatus.isCoexistenceMode
              ? 'border-primary bg-primary/[0.07] ring-1 ring-primary/35'
              : 'border-border bg-surface/45 hover:border-border-strong',
          )}
        >
          <div className="text-[13px] font-semibold text-foreground">
            {tx('标准快捷键组合', 'Standard preset')}
          </div>
          <div className="mt-1 font-mono text-[11.5px] text-primary">
            Ctrl + Shift + V / F / Del
          </div>
          <div className="mt-1.5 text-[11.5px] text-muted-foreground">
            {tx(
              '经典剪贴板唤起与检索快捷组合',
              'Classic clipboard launcher and quick-search bindings',
            )}
          </div>
        </button>
      </div>

      <SectionBlock
        title={tx(
          '当前绑定状态（点击任意项录制自定义快捷键）',
          'Active Bindings (click to record)',
        )}
      >
        {[
          {
            key: 'hotkey' as const,
            label: tx('唤起快速粘贴', 'Toggle Quick Paste'),
            val: settings.hotkey,
            ok: hotkeyStatus?.hotkeyActive ?? true,
            allowClear: false,
          },
          {
            key: 'searchHotkey' as const,
            label: tx('打开并聚焦搜索', 'Open & Focus Search'),
            val: settings.searchHotkey,
            ok: hotkeyStatus?.searchHotkeyActive ?? true,
            allowClear: false,
          },
          {
            key: 'redactHotkey' as const,
            label: tx('全局一键脱敏粘贴', 'Global Redact & Paste'),
            val: settings.redactHotkey,
            ok: hotkeyStatus?.redactHotkeyActive ?? true,
            allowClear: true,
          },
          {
            key: 'plainPasteHotkey' as const,
            label: tx('全局纯文本粘贴', 'Global Plain Text Paste'),
            val: settings.plainPasteHotkey,
            ok: hotkeyStatus?.plainPasteHotkeyActive ?? false,
            allowClear: true,
          },
          {
            key: 'pauseToggleHotkey' as const,
            label: tx('一键暂停/恢复监控', 'Toggle Pause Monitoring'),
            val: settings.pauseToggleHotkey,
            ok: hotkeyStatus?.pauseToggleHotkeyActive ?? false,
            allowClear: true,
          },
          {
            key: 'captureOcrHotkey' as const,
            label: tx('区域截屏识字 (OCR)', 'Region Screen Capture OCR'),
            val: settings.captureOcrHotkey,
            ok: hotkeyStatus?.captureOcrHotkeyActive ?? false,
            allowClear: true,
          },
          {
            key: 'clearHotkey' as const,
            label: tx('清理未保护历史', 'Clear Unprotected History'),
            val: settings.clearHotkey,
            ok: hotkeyStatus?.clearHotkeyActive ?? true,
            allowClear: true,
          },
        ].map((row) => (
          <SettingRow key={row.key} title={row.label}>
            <HotkeyRecorder
              value={row.val}
              active={row.ok}
              allowClear={row.allowClear}
              onChange={(next) => patch({ [row.key]: next } as Partial<Settings>)}
            />
          </SettingRow>
        ))}
      </SectionBlock>
    </div>
  )
}

export default HotkeysSettingsTab
