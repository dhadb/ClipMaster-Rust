import React from 'react'
import { useClipboardStore } from '@/store/clipboardStore'
import type { LanguageSetting, QuickPastePosition, Settings } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const GeneralSettingsTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const tx = useTx()

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock title={tx('粘贴与窗口行为', 'Paste & Window Behaviour')}>
        <SettingRow
          title={tx('快速粘贴（自动回贴到原窗口）', 'Quick paste (auto-paste to target window)')}
          description={tx(
            '在快速粘贴模式按 Enter 或双击时，自动切回原应用并发送 Ctrl+V',
            'Pressing Enter or double-clicking in Quick Paste sends Ctrl+V to the previous app',
          )}
        >
          <Switch checked={settings.quickPaste} onCheckedChange={(v) => patch({ quickPaste: v })} />
        </SettingRow>

        <SettingRow
          title={tx('快速粘贴窗口弹出位置', 'Quick Paste window position')}
          description={tx(
            '多显示器或带鱼屏推荐跟随鼠标所在屏或输入光标附近弹出',
            'Position Quick Paste near the active caret, cursor monitor, or saved location',
          )}
        >
          <Select
            value={settings.quickPastePosition}
            onValueChange={(v) => patch({ quickPastePosition: v as QuickPastePosition })}
          >
            <SelectTrigger className="w-44">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="cursor-monitor">
                {tx('鼠标所在屏幕居中', 'Cursor monitor center')}
              </SelectItem>
              <SelectItem value="caret-or-cursor">
                {tx('跟随输入光标/鼠标', 'Follow caret / cursor')}
              </SelectItem>
              <SelectItem value="remember-last">
                {tx('记住上次位置', 'Remember last position')}
              </SelectItem>
              <SelectItem value="center">{tx('主屏幕居中', 'Primary center')}</SelectItem>
            </SelectContent>
          </Select>
        </SettingRow>

        <SettingRow
          title={tx('复制后自动隐藏窗口', 'Hide window after copying')}
          description={tx(
            '在资料库中复制条目后自动收起到系统托盘',
            'Minimize to system tray after copying an item',
          )}
        >
          <Switch
            checked={settings.hideAfterCopy}
            onCheckedChange={(v) => patch({ hideAfterCopy: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('关闭窗口时最小化到系统托盘', 'Minimize to tray on close')}
          description={tx(
            '保持后台零轮询监听剪贴板变化',
            'Listen for clipboard changes with zero idle CPU',
          )}
        >
          <Switch
            checked={settings.minimizeToTray}
            onCheckedChange={(v) => patch({ minimizeToTray: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('开机自动启动', 'Launch at startup')}
          description={tx(
            '开机后在后台静默运行并随时响应快捷键',
            'Start silently in the background when Windows starts',
          )}
        >
          <Switch checked={settings.autoStart} onCheckedChange={(v) => patch({ autoStart: v })} />
        </SettingRow>
      </SectionBlock>

      <SectionBlock title={tx('捕获、反馈与语言', 'Capture, Feedback & Language')}>
        <SettingRow
          title={tx('记录剪贴板图片与截图', 'Capture images and screenshots')}
          description={tx(
            '自动压缩、加密落盘并生成 256px 缩略图',
            'Compress, encrypt on disk, and generate 256px thumbnails',
          )}
        >
          <Switch
            checked={settings.recordImages}
            onCheckedChange={(v) => patch({ recordImages: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('快速粘贴底部实时预览条', 'Quick Paste live preview bar')}
          description={tx(
            '选中长文本/代码/图片时在快速粘贴底部显示预览',
            'Show a compact preview strip for the selected item in Quick Paste',
          )}
        >
          <Switch
            checked={settings.showPreview}
            onCheckedChange={(v) => patch({ showPreview: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('复制成功微音效', 'Copy sound feedback')}
          description={tx('复制时播放轻柔提示音', 'Play a subtle chime when copying')}
        >
          <Switch
            checked={settings.soundEnabled}
            onCheckedChange={(v) => patch({ soundEnabled: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('界面语言', 'Interface language')}
          description={tx(
            '切换中英文界面或跟随系统设置',
            'Choose display language or follow Windows',
          )}
        >
          <Select
            value={settings.language}
            onValueChange={(v) => patch({ language: v as LanguageSetting })}
          >
            <SelectTrigger className="w-36">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="system">{tx('跟随系统', 'System default')}</SelectItem>
              <SelectItem value="zh-CN">简体中文</SelectItem>
              <SelectItem value="en-US">English</SelectItem>
            </SelectContent>
          </Select>
        </SettingRow>
      </SectionBlock>
    </div>
  )
}

export default GeneralSettingsTab
