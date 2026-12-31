import { useEffect, useState } from 'react'
import { errorMessage, inspectLaunch, launchServer, serverRunning, stopServer, type LaunchInfo } from './api'
import { Icon } from './Icon'
import { Modal } from './Modal'

export function Launch({ slug }: { slug: string }) {
  const [open, setOpen] = useState(false)
  return <>
    <button className="primary" onClick={() => setOpen(true)}><Icon name="play" /> Запустить</button>
    {open && <LaunchDialog slug={slug} close={() => setOpen(false)} />}
  </>
}

function LaunchDialog({ slug, close }: { slug: string; close: () => void }) {
  const [info, setInfo] = useState<LaunchInfo>()
  const [launcher, setLauncher] = useState('')
  const [eula, setEula] = useState(false)
  const [download, setDownload] = useState(false)
  const [phase, setPhase] = useState<'ready' | 'starting' | 'running' | 'stopping' | 'done'>('ready')
  const [error, setError] = useState('')
  const active = phase === 'running' || phase === 'stopping'

  useEffect(() => {
    inspectLaunch(slug).then((result) => {
      setInfo(result)
      setLauncher(result.launchers[0])
    }).catch((reason) => setError(errorMessage(reason, 'Не удалось подготовить запуск.')))
  }, [slug])

  useEffect(() => {
    if (!active) return
    const timer = setInterval(async () => {
      try {
        if (await serverRunning()) return
      } catch (reason) {
        setError(errorMessage(reason, 'Не удалось проверить состояние сервера.'))
      }
      setPhase('done')
    }, 1000)
    return () => clearInterval(timer)
  }, [active])

  async function start() {
    setError('')
    setPhase('starting')
    try {
      await launchServer(slug, launcher, eula, download)
      setPhase('running')
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось запустить сервер.'))
      setPhase('ready')
    }
  }

  async function stop() {
    setPhase('stopping')
    try {
      await stopServer()
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось остановить сервер.'))
      setPhase('running')
    }
  }

  return <Modal title="Запуск сервера" busy={active || phase === 'starting'} onClose={close}>
    <div className="form">
      {!info && !error && <p role="status">Ищем Java и файлы сервера…</p>}
      {info && <p className="muted launch-path">Прогресс сохранится в рабочей копии<br />{info.directory}</p>}
      {info && phase === 'ready' && <>
        <label>Файл запуска<select value={launcher} onChange={(e) => setLauncher(e.target.value)}>
          {info.launchers.map((name) => <option key={name}>{name}</option>)}
        </select></label>
        {info.installed ? <p>Найдена Java {info.java}</p> :
          <label className="check"><input type="checkbox" checked={download} onChange={(e) => setDownload(e.target.checked)} />
            Скачать Temurin {info.java} в архив</label>}
        <p>Запускайте только доверенные сборки. Моды и плагины получат доступ к вашим файлам.</p>
        <label className="check"><input type="checkbox" checked={eula} onChange={(e) => setEula(e.target.checked)} />
          <span>Я принимаю <a href="https://www.minecraft.net/eula" target="_blank" rel="noreferrer">EULA Minecraft</a></span></label>
      </>}
      {phase === 'starting' && <p role="status">{download ? 'Загружаем Java и готовим сервер…' : 'Готовим рабочую копию…'}</p>}
      {phase === 'running' && <p role="status">Java запущена. Готовность сервера можно проверить в worldshelf.log. Перед выходом остановите сервер.</p>}
      {phase === 'stopping' && <p role="status">Ждём сохранения мира и остановки сервера…</p>}
      {phase === 'done' && !error && <p role="status">Сервер остановлен.</p>}
      {error && <p className="notice" role="alert">{error}</p>}
      <div className="actions dialog-actions">
        {phase === 'running' && <button onClick={stop}>Остановить сервер</button>}
        {(phase === 'ready' || phase === 'done') && <button onClick={close}>Закрыть</button>}
        {info && phase === 'ready' && <button className="primary" disabled={!eula || (!info.installed && !download)} onClick={start}>
          {download ? 'Скачать и запустить' : 'Запустить сервер'}
        </button>}
      </div>
    </div>
  </Modal>
}
