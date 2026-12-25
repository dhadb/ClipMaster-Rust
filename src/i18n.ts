import { useMemo } from 'react'
import { useClipboardStore } from './store/clipboardStore'
import type { ClipboardType, LanguageSetting } from './types/clipboard'

const zhCN = {
  'app.name': 'ClipMaster',
  'app.subtitle': '本地优先 · 加密守护',
  'app.paused': '监控已暂停',
  'app.loading': '正在启动 ClipMaster...',
  'app.loadFailed': '初始化失败',
  'app.retry': '重新加载',

  'mode.quick': '快速粘贴',
  'mode.library': '资料库',
  'mode.switchToLibrary': '切换到三栏资料库',
  'mode.switchToQuick': '切换到紧凑快速粘贴',

  'nav.history': '全部历史',
  'nav.favorites': '收藏夹',
  'nav.collections': '智能集合',
  'nav.stats': '使用统计',
  'nav.settings': '系统设置',
  'nav.workspaces': '工作区筛选',
  'nav.allWorkspaces': '全部工作区',
  'nav.legacyBadge': '发现可导入数据',

  'search.placeholder': '搜索内容、拼音、OCR 识字图、#标签，或输入 type: is: has:ocr',
  'search.quickPlaceholder': '搜索 · Enter 秒贴 · Tab 转换管道 · Shift+Enter 纯文本...',
  'search.addSnippet': '新建片段',
  'search.filters': '筛选与排序',
  'search.clear': '清空搜索',
  'search.reset': '重置筛选',
  'search.saveFilter': '保存为智能集合',
  'search.totalCount': '共 {count} 条',
  'search.filteredCount': '{filtered} / {total} 条',
  'search.timeAll': '全部时间',
  'search.timeToday': '今天',
  'search.timeWeek': '近 7 天',
  'search.sortNewest': '最新优先',
  'search.sortOldest': '最早优先',
  'search.sortUsed': '最常复制',
  'search.allTypes': '全部',
  'search.syntaxHint': '支持语法：#标签  type:code  is:pinned  is:favorite  app:vscode  has:rich',

  'group.today': '今天',
  'group.yesterday': '昨天',
  'group.week': '近 7 天',
  'group.earlier': '更早之前',

  'item.copy': '复制',
  'item.copied': '已复制',
  'item.paste': '快速粘贴',
  'item.pastePlain': '纯文本粘贴',
  'item.copyPlain': '复制纯文本',
  'item.pin': '置顶',
  'item.unpin': '取消置顶',
  'item.favorite': '收藏',
  'item.unfavorite': '取消收藏',
  'item.addToStack': '加入粘贴栈',
  'item.inStack': '已在栈中',
  'item.delete': '删除',
  'item.edit': '编辑详情',
  'item.openLink': '打开链接',
  'item.cleanLink': '复制净化链接',
  'item.formatJson': '格式化复制',
  'item.minifyJson': '压缩复制',
  'item.saveImage': '另存为 PNG',
  'item.showInFolder': '在资源管理器中定位',
  'item.verification': '验证码',
  'item.chars': '{count} 字',
  'item.copyCount': '复制 {count} 次',
  'item.richBadge': '富文本',
  'item.imagePreview': '图片剪贴板记录',

  'inspector.title': '内容检查器',
  'inspector.emptyTitle': '选择一条记录预览',
  'inspector.emptyDesc': '支持实时色板、JSON 格式化、代码着色、Markdown 渲染与图片缩放预览',
  'inspector.source': '来源应用',
  'inspector.workspace': '所属工作区',
  'inspector.updated': '最近复制',
  'inspector.created': '首次捕获',
  'inspector.copies': '复制次数',
  'inspector.tags': '标签管理',
  'inspector.timeline': '复制时间线',
  'inspector.raw': '源码',
  'inspector.rendered': '渲染预览',
  'inspector.workspacePlaceholder': '输入自定义工作区名称后回车...',
  'inspector.editContent': '编辑内容',
  'inspector.saveEdit': '保存修改',
  'inspector.cancelEdit': '取消',

  'empty.title': '剪贴板历史为空',
  'empty.desc': '复制任意文本、代码、链接、截图或文件，将自动为你即时记录',
  'empty.filteredTitle': '没有匹配的记录',
  'empty.filteredDesc': '尝试调整搜索词或清除筛选条件',
  'empty.createBtn': '新建常用片段',
  'empty.importLegacyBtn': '导入本地历史数据',

  'bulk.selected': '已选 {count} 项',
  'bulk.selectAll': '全选当前',
  'bulk.pin': '批量置顶',
  'bulk.favorite': '批量收藏',
  'bulk.addTag': '加标签',
  'bulk.delete': '批量删除',
  'bulk.exit': '退出多选',

  'stack.title': '粘贴队列',
  'stack.next': '复制下一条',
  'stack.clear': '清空',

  'privacy.active': '实时监听中',
  'privacy.pausedTimed': '已暂停监控',
  'privacy.pausedManual': '手动暂停中',
  'privacy.pausedApp': '当前应用暂停中',
  'privacy.protected': '今日已拦截 {count} 条敏感内容',
  'privacy.resume': '恢复监控',
  'privacy.pause5': '暂停 5 分钟',
  'privacy.pause30': '暂停 30 分钟',
  'privacy.pause60': '暂停 60 分钟',
  'privacy.pauseManual': '暂停直到手动恢复',
  'privacy.pauseApp': '当前应用期间暂停',

  'legacy.bannerTitle': '发现可导入的本地剪贴板数据',
  'legacy.bannerDesc':
    '包含 {items} 条历史（{favorites} 条收藏、{images} 张图片）· 只读安全导入，不影响原文件',
  'legacy.openWizard': '一键导入',
  'legacy.wizardTitle': '导入本地剪贴板数据',
  'legacy.safePromise':
    '安全说明：仅以只读方式读取本地历史数据，不会修改、移动或删除原目录中的任何文件；导入后的数据将独立加密保存在本应用目录中。',
  'legacy.optHistory': '导入历史记录（保留收藏、置顶、标签、工作区与时间线）',
  'legacy.optImages': '导入图片缓存（自动解密并重新加密保存）',
  'legacy.optSettings': '同步外观、隐私与清理偏好（保留当前快捷键与自启设置）',
  'legacy.startImport': '开始安全导入',
  'legacy.importing': '正在解密并导入...',
  'legacy.done': '已成功导入 {items} 条记录与 {images} 张图片！',

  'toast.copied': '已复制到剪贴板',
  'toast.copiedPlain': '已复制纯文本',
  'toast.deleted': '已删除 {count} 条记录',
  'toast.undo': '撤销删除',
  'toast.restored': '已恢复 {count} 条记录',
  'toast.saved': '已保存修改',
  'toast.exported': '备份已导出',
  'toast.imported': '已导入 {count} 条记录',
  'toast.cacheCleaned': '已清理 {count} 个孤立图片缓存（释放 {size}）',

  'type.text': '文本',
  'type.link': '链接',
  'type.email': '邮箱',
  'type.color': '颜色',
  'type.number': '数字',
  'type.code': '代码',
  'type.long-text': '长文本',
  'type.json': 'JSON',
  'type.markdown': 'Markdown',
  'type.file-path': '路径',
  'type.file-list': '文件',
  'type.phone': '电话',
  'type.image': '图片',
} as const

type Key = keyof typeof zhCN

const enUS: Record<Key, string> = {
  'app.name': 'ClipMaster',
  'app.subtitle': 'Local-First · Encrypted',
  'app.paused': 'Monitoring Paused',
  'app.loading': 'Starting ClipMaster...',
  'app.loadFailed': 'Initialization failed',
  'app.retry': 'Retry',

  'mode.quick': 'Quick Paste',
  'mode.library': 'Library',
  'mode.switchToLibrary': 'Switch to Library Workspace',
  'mode.switchToQuick': 'Switch to Quick Paste',

  'nav.history': 'All History',
  'nav.favorites': 'Favorites',
  'nav.collections': 'Collections',
  'nav.stats': 'Statistics',
  'nav.settings': 'Settings',
  'nav.workspaces': 'Workspaces',
  'nav.allWorkspaces': 'All Workspaces',
  'nav.legacyBadge': 'Local Data Available',

  'search.placeholder': 'Search text, OCR images, pinyin, #tag, or type: has:ocr',
  'search.quickPlaceholder': 'Search · Enter paste · Tab smart actions · Shift+Enter plain...',
  'search.addSnippet': 'New Snippet',
  'search.filters': 'Filters & Sort',
  'search.clear': 'Clear',
  'search.reset': 'Reset Filters',
  'search.saveFilter': 'Save Collection',
  'search.totalCount': '{count} items',
  'search.filteredCount': '{filtered} / {total}',
  'search.timeAll': 'All Time',
  'search.timeToday': 'Today',
  'search.timeWeek': 'Last 7 Days',
  'search.sortNewest': 'Newest',
  'search.sortOldest': 'Oldest',
  'search.sortUsed': 'Most Used',
  'search.allTypes': 'All',
  'search.syntaxHint': 'Syntax: #tag  type:code  is:pinned  is:favorite  app:vscode  has:rich',

  'group.today': 'Today',
  'group.yesterday': 'Yesterday',
  'group.week': 'Last 7 Days',
  'group.earlier': 'Earlier',

  'item.copy': 'Copy',
  'item.copied': 'Copied',
  'item.paste': 'Quick Paste',
  'item.pastePlain': 'Paste Plain Text',
  'item.copyPlain': 'Copy Plain Text',
  'item.pin': 'Pin',
  'item.unpin': 'Unpin',
  'item.favorite': 'Favorite',
  'item.unfavorite': 'Unfavorite',
  'item.addToStack': 'Add to Stack',
  'item.inStack': 'In Stack',
  'item.delete': 'Delete',
  'item.edit': 'Edit',
  'item.openLink': 'Open Link',
  'item.cleanLink': 'Copy Clean URL',
  'item.formatJson': 'Copy Pretty JSON',
  'item.minifyJson': 'Copy Minified',
  'item.saveImage': 'Save as PNG',
  'item.showInFolder': 'Reveal in Explorer',
  'item.verification': 'OTP Code',
  'item.chars': '{count} chars',
  'item.copyCount': '{count}×',
  'item.richBadge': 'Rich',
  'item.imagePreview': 'Clipboard Image',

  'inspector.title': 'Inspector',
  'inspector.emptyTitle': 'Select an item to inspect',
  'inspector.emptyDesc':
    'Interactive color swatches, JSON formatter, syntax view, Markdown preview, and zoomable images',
  'inspector.source': 'Source App',
  'inspector.workspace': 'Workspace',
  'inspector.updated': 'Last Copied',
  'inspector.created': 'First Captured',
  'inspector.copies': 'Copy Count',
  'inspector.tags': 'Tags',
  'inspector.timeline': 'Copy Timeline',
  'inspector.raw': 'Raw',
  'inspector.rendered': 'Preview',
  'inspector.workspacePlaceholder': 'Name workspace and press Enter...',
  'inspector.editContent': 'Edit Content',
  'inspector.saveEdit': 'Save',
  'inspector.cancelEdit': 'Cancel',

  'empty.title': 'Clipboard history is empty',
  'empty.desc': 'Copy any text, code, link, screenshot, or file to capture it automatically.',
  'empty.filteredTitle': 'No matching items',
  'empty.filteredDesc': 'Try adjusting your search query or clearing active filters.',
  'empty.createBtn': 'New Snippet',
  'empty.importLegacyBtn': 'Import Local History',

  'bulk.selected': '{count} selected',
  'bulk.selectAll': 'Select All',
  'bulk.pin': 'Pin',
  'bulk.favorite': 'Favorite',
  'bulk.addTag': 'Tag',
  'bulk.delete': 'Delete',
  'bulk.exit': 'Done',

  'stack.title': 'Paste Queue',
  'stack.next': 'Copy Next',
  'stack.clear': 'Clear',

  'privacy.active': 'Listening',
  'privacy.pausedTimed': 'Paused',
  'privacy.pausedManual': 'Paused Manually',
  'privacy.pausedApp': 'Paused for App',
  'privacy.protected': '{count} sensitive blocked today',
  'privacy.resume': 'Resume',
  'privacy.pause5': 'Pause 5 min',
  'privacy.pause30': 'Pause 30 min',
  'privacy.pause60': 'Pause 60 min',
  'privacy.pauseManual': 'Pause until resumed',
  'privacy.pauseApp': 'Pause for current app',

  'legacy.bannerTitle': 'Importable Local Clipboard Data Found',
  'legacy.bannerDesc':
    '{items} items ({favorites} favorites, {images} images) · Safe read-only import',
  'legacy.openWizard': 'Import',
  'legacy.wizardTitle': 'Import Local Clipboard Data',
  'legacy.safePromise':
    'Safety Note: Source files are opened strictly read-only and never modified. Imported records are encrypted and stored independently.',
  'legacy.optHistory': 'Import clipboard history (favorites, pins, tags, workspaces, timelines)',
  'legacy.optImages': 'Import image cache (decrypted and re-encrypted locally)',
  'legacy.optSettings': 'Sync theme, privacy & retention preferences (keeps current hotkeys)',
  'legacy.startImport': 'Start Safe Import',
  'legacy.importing': 'Importing...',
  'legacy.done': 'Imported {items} items and {images} images!',

  'toast.copied': 'Copied to clipboard',
  'toast.copiedPlain': 'Copied as plain text',
  'toast.deleted': 'Deleted {count} item(s)',
  'toast.undo': 'Undo',
  'toast.restored': 'Restored {count} item(s)',
  'toast.saved': 'Changes saved',
  'toast.exported': 'Backup exported',
  'toast.imported': 'Imported {count} item(s)',
  'toast.cacheCleaned': 'Cleaned {count} orphan image(s) ({size})',

  'type.text': 'Text',
  'type.link': 'Link',
  'type.email': 'Email',
  'type.color': 'Color',
  'type.number': 'Number',
  'type.code': 'Code',
  'type.long-text': 'Long Text',
  'type.json': 'JSON',
  'type.markdown': 'Markdown',
  'type.file-path': 'Path',
  'type.file-list': 'Files',
  'type.phone': 'Phone',
  'type.image': 'Image',
}

export function resolveLanguage(setting: LanguageSetting): 'zh-CN' | 'en-US' {
  if (setting === 'zh-CN' || setting === 'en-US') return setting
  const nav = typeof navigator !== 'undefined' ? navigator.language : 'zh-CN'
  return nav.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US'
}

export function useI18n() {
  const setting = useClipboardStore((s) => s.settings.language)
  const language = resolveLanguage(setting)

  return useMemo(() => {
    const dict = language === 'zh-CN' ? zhCN : enUS
    const t = (key: Key, vars?: Record<string, string | number>) => {
      let str: string = dict[key] ?? key
      if (vars) {
        for (const [k, v] of Object.entries(vars)) {
          str = str.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v))
        }
      }
      return str
    }
    const typeLabel = (type: ClipboardType | string) => {
      const k = `type.${type}` as Key
      return dict[k] ?? type
    }
    return { t, typeLabel, language }
  }, [language])
}
