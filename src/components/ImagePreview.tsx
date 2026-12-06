import React, { useEffect, useState } from 'react'
import { Image as ImageIcon } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'

const imageCache = new Map<string, string>()
const MAX_CACHE_ENTRIES = 120

interface Props {
  imagePath?: string
  size?: 'thumb' | 'detail'
  className?: string
  alt?: string
}

const ImagePreview: React.FC<Props> = ({ imagePath, size = 'thumb', className = '', alt = 'Clipboard image' }) => {
  const cacheKey = imagePath ? `${size}:${imagePath}` : ''
  const [src, setSrc] = useState<string | null>(() => (cacheKey ? imageCache.get(cacheKey) ?? null : null))
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    if (!imagePath || !isTauriRuntime()) {
      setSrc(null)
      return
    }
    const cached = imageCache.get(cacheKey)
    if (cached) {
      setSrc(cached)
      setFailed(false)
      return
    }
    let alive = true
    setFailed(false)
    void clipmasterAPI
      .getImageDataUrl(imagePath, size)
      .then((url) => {
        if (!alive) return
        if (url) {
          if (imageCache.size >= MAX_CACHE_ENTRIES) {
            const oldest = imageCache.keys().next().value
            if (oldest) imageCache.delete(oldest)
          }
          imageCache.set(cacheKey, url)
          setSrc(url)
        } else {
          setFailed(true)
        }
      })
      .catch(() => {
        if (alive) setFailed(true)
      })
    return () => {
      alive = false
    }
  }, [cacheKey, imagePath, size])

  if (failed || !imagePath) {
    return (
      <div
        className={`flex items-center justify-center rounded-lg ${className}`}
        style={{ background: 'var(--bg-elevated)', color: 'var(--text-tertiary)' }}
      >
        <ImageIcon size={size === 'thumb' ? 16 : 28} />
      </div>
    )
  }

  if (!src) {
    return (
      <div
        className={`animate-pulse rounded-lg ${className}`}
        style={{ background: 'var(--bg-elevated)' }}
      />
    )
  }

  return (
    <img
      src={src}
      alt={alt}
      draggable={false}
      className={`rounded-lg object-contain ${className}`}
    />
  )
}

export default ImagePreview
