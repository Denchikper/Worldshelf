import { useState } from 'react'
import { chooseScreenshot, errorMessage, previewCover, setCover } from './api'
import { Cover, presets } from './Cover'
import { Icon } from './Icon'
import { Modal } from './Modal'

export function CoverDialog({ slug, cover, onClose, onSaved }: {
  slug: string
  cover?: string
  onClose: () => void
  onSaved: (cover?: string) => void
}) {
  const [selection, setSelection] = useState(cover)
  const [source, setSource] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  function select(image?: string, path?: string) {
    setSelection(image)
    setSource(path)
    setError('')
  }

  async function pick() {
    setBusy(true)
    setError('')
    try {
      const file = await chooseScreenshot('Выберите обложку')
      if (typeof file === 'string') select(await previewCover(file), file)
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось открыть изображение.'))
    } finally {
      setBusy(false)
    }
  }

  async function save() {
    setBusy(true)
    setError('')
    try {
      const choice = source ? { source } : selection ? { preset: selection } : {}
      const updated = await setCover(slug, choice)
      onSaved(updated.cover)
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось сохранить обложку.'))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Modal title="Обложка сервера" busy={busy} onClose={onClose}>
      <div className="modal-body cover-dialog">
        <Cover slug={slug} cover={selection} />
        <div className="cover-gallery" role="group" aria-label="Галерея обложек">
          {presets.map(({ id, label, src }) => (
            <button key={id} disabled={busy} aria-label={label} title={label}
              aria-pressed={selection === id} onClick={() => select(id)}>
              <img src={src} className="cover" alt="" />
            </button>
          ))}
          <button disabled={busy} aria-label="Выбрать файл обложки" onClick={() => void pick()}>
            <Icon name="plus" />
          </button>
        </div>
        <div className="actions">
          <button disabled={busy} className="ghost" onClick={() => void pick()}>
            <Icon name="photo" /> Своё фото
          </button>
          <span className="muted">PNG, JPEG</span>
          <button className="ghost" disabled={busy} aria-pressed={!selection} onClick={() => select()}>
            Автоматически
          </button>
        </div>
        {error && <p className="notice" role="alert">{error}</p>}
      </div>
      <div className="modal-footer">
        <button disabled={busy} onClick={onClose}>Отмена</button>
        <button className="primary" disabled={busy || selection === cover} onClick={() => void save()}>Сохранить</button>
      </div>
    </Modal>
  )
}
