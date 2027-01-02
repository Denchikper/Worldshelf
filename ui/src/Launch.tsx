import { useEffect, useState } from 'react'
import { errorMessage, inspectLaunch, launchServer, type Entry, type LaunchInfo } from './api'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { ExternalLink } from './ExternalLink'
import './Launch.css'

export type LaunchProps = {
  activeSlug?: string
  onStarted: (server: Entry) => void
  onRestore: () => void
}

export function Launch({ server, activeSlug, onStarted, onRestore }: LaunchProps & { server: Entry }) {
  const [open, setOpen] = useState(false)
  if (activeSlug === server.slug) {
    return <button className="primary" onClick={onRestore}><Icon name="terminal" /> Консоль</button>
  }
  return <>
    <button className="primary" disabled={!!activeSlug} title={activeSlug ? 'Сначала остановите другой сервер' : undefined}
      onClick={() => setOpen(true)}><Icon name="play" /> Запустить</button>
    {open && <LaunchDialog server={server} close={() => setOpen(false)} onStarted={onStarted} />}
  </>
}

function LaunchDialog({ server, close, onStarted }: { server: Entry; close: () => void; onStarted: LaunchProps['onStarted'] }) {
  const [info, setInfo] = useState<LaunchInfo>()
  const [launcher, setLauncher] = useState('')
  const [eula, setEula] = useState(false)
  const [download, setDownload] = useState(false)
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState('')
  const { slug, cover, passport } = server

  useEffect(() => {
    let current = true
    inspectLaunch(slug).then((result) => {
      if (!current) return
      setInfo(result)
      setLauncher(result.launchers[0])
    }).catch((reason) => {
      if (current) setError(errorMessage(reason, 'Не удалось подготовить запуск.'))
    })
    return () => { current = false }
  }, [slug])

  async function start() {
    setError('')
    setStarting(true)
    try {
      await launchServer(slug, launcher, eula, download)
      close()
      onStarted(server)
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось запустить сервер.'))
      setStarting(false)
    }
  }

  return <Modal title="Запуск сервера" busy={starting} onClose={close}
    server={{ slug, cover, name: passport.name, minecraft: passport.minecraft }}>
    <div className="modal-body form launch-form">
      {!info && !error && <p role="status">Ищем Java и файлы сервера…</p>}
      {info && !starting && <>
        <fieldset className="launch-files"><legend>Файл запуска</legend>
          {info.launchers.map((name) => <label key={name}>
            {info.launchers.length > 1 && <input type="radio" name="launcher" value={name}
              checked={launcher === name} onChange={() => setLauncher(name)} />}
            <code>{name}</code>
            {(name === 'run.sh' || name === 'run.bat') && <small>Forge</small>}
          </label>)}
        </fieldset>
        {info.installed ? <div className="launch-info">
          <Icon name="coffee" /><strong>Java {info.java}</strong><span>✓ Найдена</span>
        </div> : <label className="check"><input type="checkbox" checked={download} onChange={(e) => setDownload(e.target.checked)} />
          Скачать Temurin {info.java} в архив</label>}
        <div className="launch-info">
          <Icon name="folder" /><div><strong>Рабочая копия</strong>
            <p className="muted launch-path">{info.directory}</p></div>
        </div>
        <div className="launch-consent">
          <label className="check"><input type="checkbox" checked={eula} onChange={(e) => setEula(e.target.checked)} />
            <span>Я принимаю <ExternalLink url="https://www.minecraft.net/eula">EULA Minecraft ↗</ExternalLink></span></label>
          <p className="muted">Запускайте только доверенные сборки. Моды и плагины получат доступ к вашим файлам.</p>
        </div>
      </>}
      {starting && <p role="status">{download ? 'Загружаем Java и готовим сервер…' : 'Готовим рабочую копию…'}</p>}
      {error && <p className="notice" role="alert">{error}</p>}
    </div>
    {!starting && <div className="modal-footer">
      <button onClick={close}>Отмена</button>
      {info && <button className="primary" disabled={!eula || (!info.installed && !download)} onClick={start}>
        <Icon name="play" />{download ? 'Скачать и запустить' : 'Запустить сервер'}
      </button>}
    </div>}
  </Modal>
}
