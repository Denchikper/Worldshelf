import { useEffect, useRef, type ReactNode } from 'react'

export function Modal({ title, onClose, children, busy = false }: {
  title: string
  onClose: () => void
  children: ReactNode
  busy?: boolean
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
    <dialog ref={dialog} aria-label={title} onCancel={(event) => {
      event.preventDefault()
      if (!busy) onClose()
    }}>
      <h2>{title}</h2>
      {children}
    </dialog>
  )
}
