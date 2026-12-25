import React, { useState } from 'react'
import { motion } from 'framer-motion'
import { Database, Keyboard, Palette, Shield, Sliders, Wand2, Workflow } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import type { Settings } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import GeneralSettingsTab from './settings/GeneralSettingsTab'
import SmartPipelinesTab from './settings/SmartPipelinesTab'
import AutomationRulesTab from './settings/AutomationRulesTab'
import AppearanceSettingsTab from './settings/AppearanceSettingsTab'
import HotkeysSettingsTab from './settings/HotkeysSettingsTab'
import PrivacySettingsTab from './settings/PrivacySettingsTab'
import RetentionAndBackupSection from './settings/RetentionAndBackupSection'

type Section = 'general' | 'smart' | 'rules' | 'appearance' | 'hotkeys' | 'privacy' | 'storage'

const SettingsPanel: React.FC = () => {
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const [section, setSection] = useState<Section>('general')

  const patch = (p: Partial<Settings>) => {
    void updateSettings(p).catch((err) =>
      notify(`${tx('保存失败', 'Save failed')}: ${String(err)}`, 'danger'),
    )
  }

  const sections: Array<{ id: Section; label: string; icon: typeof Sliders }> = [
    { id: 'general', label: tx('常规与交互', 'General'), icon: Sliders },
    { id: 'smart', label: tx('智能与管道', 'Smart & Pipelines'), icon: Wand2 },
    { id: 'rules', label: tx('自动规则与CLI', 'Rules & CLI'), icon: Workflow },
    { id: 'appearance', label: tx('外观与质感', 'Appearance'), icon: Palette },
    { id: 'hotkeys', label: tx('快捷键', 'Shortcuts'), icon: Keyboard },
    { id: 'privacy', label: tx('隐私与过滤', 'Privacy'), icon: Shield },
    { id: 'storage', label: tx('存储与关于', 'Storage & About'), icon: Database },
  ]

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[760px] px-8 py-7 space-y-6 animate-in fade-in-0 duration-200">
        <header className="space-y-1">
          <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
            {t('nav.settings')}
          </h1>
          <p className="text-[12.5px] text-muted-foreground">
            {tx(
              '偏好设置、主题质感、快捷键、隐私守护与本地加密存储',
              'Preferences, appearance, shortcuts, privacy & local storage',
            )}
          </p>
        </header>

        <div className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-foreground/[0.03] p-1">
          {sections.map(({ id, label, icon: Icon }) => {
            const active = section === id
            return (
              <button
                key={id}
                type="button"
                onClick={() => setSection(id)}
                className={cn(
                  'relative flex h-7 items-center gap-1.5 rounded-md px-3 text-[12px] font-medium transition-colors',
                  active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {active && (
                  <motion.span
                    layoutId="settings-tab-pill"
                    transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                    className="absolute inset-0 rounded-md bg-elevated shadow-sm border border-border-strong/50"
                  />
                )}
                <Icon
                  className={cn('relative z-10 h-3.5 w-3.5', active && 'text-primary')}
                  strokeWidth={1.75}
                />
                <span className="relative z-10">{label}</span>
              </button>
            )
          })}
        </div>

        {section === 'general' && <GeneralSettingsTab patch={patch} />}
        {section === 'smart' && <SmartPipelinesTab patch={patch} />}
        {section === 'rules' && <AutomationRulesTab patch={patch} />}
        {section === 'appearance' && <AppearanceSettingsTab patch={patch} />}
        {section === 'hotkeys' && <HotkeysSettingsTab patch={patch} />}
        {section === 'privacy' && <PrivacySettingsTab patch={patch} />}
        {section === 'storage' && <RetentionAndBackupSection patch={patch} />}
      </div>
    </div>
  )
}

export default SettingsPanel
