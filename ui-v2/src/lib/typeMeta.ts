import {
  Braces,
  Code2,
  FileImage,
  FileText,
  FolderOpen,
  Hash,
  Link2,
  Mail,
  MapPin,
  Palette,
  Phone,
  Type,
  AlignLeft,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'
import type { ClipboardType } from '@shared/types/clipboard'

/** Icon + semantic color for every clipboard content type. */
export const TYPE_META: Record<ClipboardType, { Icon: LucideIcon; color: string }> = {
  text: { Icon: Type, color: 'var(--type-text)' },
  link: { Icon: Link2, color: 'var(--type-link)' },
  email: { Icon: Mail, color: 'var(--type-email)' },
  color: { Icon: Palette, color: 'var(--type-color)' },
  number: { Icon: Hash, color: 'var(--type-number)' },
  code: { Icon: Code2, color: 'var(--type-code)' },
  json: { Icon: Braces, color: 'var(--type-json)' },
  markdown: { Icon: FileText, color: 'var(--type-markdown)' },
  'long-text': { Icon: AlignLeft, color: 'var(--type-long-text)' },
  'file-path': { Icon: MapPin, color: 'var(--type-file)' },
  'file-list': { Icon: FolderOpen, color: 'var(--type-file)' },
  phone: { Icon: Phone, color: 'var(--type-number)' },
  image: { Icon: FileImage, color: 'var(--type-image)' },
}

export function typeMeta(type: ClipboardType | string) {
  return TYPE_META[type as ClipboardType] ?? TYPE_META.text
}

export function extractDomain(url: string): string | null {
  try {
    return new URL(url.trim()).hostname.replace(/^www\./, '')
  } catch {
    return null
  }
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB']
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)))
  return `${(bytes / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`
}
