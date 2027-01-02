import { useEffect, useRef, type ReactNode } from 'react'
import { Cover } from './Cover'
import { Icon } from './Icon'

export function Modal({ title, onClose, children, busy = false, server, wide }: {
  title: string
  onClose: () => void
  children: ReactNode
  busy?: boolean
  server?: { slug: string; cover?: string; name: string; minecraft?: string }
  wide?: boolean
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const element = dialog.current!
    if (!element.open) {
      if (typeof element.showModal === 'function') element.showModal()
      else element.open = true
    }
  }, [])

  return (
    <dialog ref={dialog} className={wide ? 'modal wide' : 'modal'} aria-label={title} aria-busy={busy} onCancel={(event) => {
      event.preventDefault()
      if (!busy) onClose()
    }}>
      <header className={server ? 'modal-header illustrated' : 'modal-header'}>
        {server && <>
          <Cover slug={server.slug} cover={server.cover} />
          <small>{[server.name, server.minecraft].filter(Boolean).join(' · ')}</small>
        </>}
        <h2>{title}</h2>
        {!busy && <button className="modal-close" type="button" aria-label="Закрыть окно" onClick={onClose}>
          <Icon name="close" />
        </button>}
      </header>
      {children}
    </dialog>
  )
}
