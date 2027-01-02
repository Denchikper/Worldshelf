import { useEffect, useState } from 'react'
import { errorMessage, getServer, serverSnapshot, stopServer, type Entry, type ServerSnapshot } from './api'
import { createPortal } from 'react-dom'
import { Console } from './Console'
import { Cover } from './Cover'
import { Icon } from './Icon'
import { Library } from './Library'
import { Server } from './Server'

export default function App() {
  const [slug, setSlug] = useState<string>()
  const [readySlug, setReadySlug] = useState<string>()
  const [refresh, setRefresh] = useState(0)
  const [active, setActive] = useState<Entry>()
  const [consoleSlot, setConsoleSlot] = useState<HTMLDivElement | null>(null)
  const [minimized, setMinimized] = useState(false)

  function refreshLibrary() {
    setRefresh((value) => value + 1)
  }

  // Reconnect to the Tauri child after a webview reload.
  useEffect(() => {
    let current = true
    let timer: ReturnType<typeof setTimeout>
    async function reconnect() {
      const session = await serverSnapshot().catch(() => {
        if (current) timer = setTimeout(reconnect, 1000)
      })
      if (!current || !session?.running) return
      const entry = await getServer(session.slug).catch(() => ({
        slug: session.slug, passport: { schema: 1, name: session.slug }, bytes: 0, favorite: false,
      }))
      if (current) setActive(entry)
    }
    timer = setTimeout(reconnect, 0)
    return () => { current = false; clearTimeout(timer) }
  }, [])

  return (
    <>
      <Library activeSlug={active?.slug} onSelect={setSlug} selectedSlug={readySlug} refresh={refresh} />
      {slug && <div hidden={readySlug !== slug}><Server key={slug} onReady={setReadySlug} slug={slug} onSaved={refreshLibrary} activeSlug={active?.slug}
        consoleSlot={setConsoleSlot} consoleMinimized={minimized} onStarted={(entry) => { setActive(entry); setMinimized(false) }} onRestore={() => setMinimized(false)} onBack={() => {
          setReadySlug(undefined)
          setSlug(undefined)
          refreshLibrary()
        }} /></div>}
      {active && <Session key={`session-${active.slug}`} server={active} slot={slug === active.slug ? consoleSlot : null}
        minimized={minimized || slug !== active.slug} setMinimized={(value) => { setMinimized(value); if (!value) setSlug(active.slug) }}
        close={() => { setActive(undefined); setMinimized(false) }} />}
    </>
  )
}

function Session({ server, slot, minimized, setMinimized, close }: {
  server: Entry
  slot: HTMLDivElement | null
  minimized: boolean
  setMinimized: (value: boolean) => void
  close: () => void
}) {
  const [snapshot, setSnapshot] = useState<ServerSnapshot>()
  const [stopping, setStopping] = useState(false)
  const [pollError, setPollError] = useState('')
  const [stopError, setStopError] = useState('')

  useEffect(() => {
    let current = true
    let timer: ReturnType<typeof setTimeout>
    async function poll() {
      try {
        const next = await serverSnapshot()
        if (!current) return
        setPollError('')
        if (!next) {
          close()
          return
        }
        setSnapshot(next)
        if (!next.running) return
      } catch (reason) {
        if (!current) return
        setPollError(errorMessage(reason, 'Не удалось обновить консоль. Повторяем…'))
      }
      timer = setTimeout(poll, 1000)
    }
    timer = setTimeout(poll, 0)
    return () => { current = false; clearTimeout(timer) }
  }, [])

  async function stop(force = false) {
    setStopping(true)
    setStopError('')
    try {
      await stopServer(force)
    } catch (reason) {
      setStopError(errorMessage(reason, 'Не удалось остановить сервер.'))
      setStopping(force)
    }
  }

  if (!snapshot) return <div className="server-dock" role="status">{pollError || 'Подключаем консоль…'}</div>
  const online = snapshot.running && snapshot.ready && !stopping
  return <>
    {slot && createPortal(<Console server={server} snapshot={snapshot} stopping={stopping} error={pollError || stopError}
      onStop={stop} minimized={minimized} onMinimize={() => snapshot.running ? setMinimized(true) : close()} />, slot)}
    {minimized && <aside className="server-dock">
      <Cover slug={server.slug} cover={server.cover} />
      <div>
        <strong>{server.passport.name}</strong>
        <p className={online ? 'online' : ''} role="status">
          {!snapshot.running ? 'Сервер остановлен' : stopping ? 'Остановка…' : online ? 'В сети' : 'Запуск…'}
          {online && snapshot.players !== null && ' · Онлайн ' + snapshot.players}
        </p>
      </div>
      <button onClick={() => setMinimized(false)}><Icon name="terminal" /> Консоль</button>
    </aside>}
  </>
}
