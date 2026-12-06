import { useMemo } from 'react'
import { useI18n } from '@shared/i18n'

/**
 * Inline bilingual helper for strings that are new in UI v2 (the shared i18n
 * dictionary in `src/i18n.ts` is left untouched so v1 keeps working).
 *
 *   const tx = useTx()
 *   tx('复制', 'Copy')
 */
export function useTx() {
  const { language } = useI18n()
  return useMemo(() => {
    const zh = language === 'zh-CN'
    return (zhText: string, enText: string) => (zh ? zhText : enText)
  }, [language])
}
