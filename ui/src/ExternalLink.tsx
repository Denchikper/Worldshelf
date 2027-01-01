import { useState, type ReactNode } from 'react'
import { openUrl } from '@tauri-apps/plugin-opener'
import { errorMessage } from './api'

export function ExternalLink({ url, children }: { url: string; children: ReactNode }) {
  const [error, setError] = useState('')
  return <>
    <a href={url} onClick={(event) => {
      event.preventDefault()
      setError('')
      void openUrl(url).catch((reason) => setError(errorMessage(reason, 'Не удалось открыть ссылку.')))
    }}>{children}</a>
    {error && <span role="alert" className="notice">{error}</span>}
  </>
}
