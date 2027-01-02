import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { errorMessage, readServerLog, sendCommand, type Entry, type ServerSnapshot } from './api'
import { Cover } from './Cover'
import { formatLoader, formatSize } from './format'
import './Console.css'

function uptime(seconds: number) {
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, Math.floor(seconds % 60)]
    .map((value) => String(value).padStart(2, '0')).join(':')
}

function Trend({ value, second }: { value: number | null; second: number }) {
  const [points, setPoints] = useState<{ time: number; value: number }[]>([])
  useEffect(() => {
    if (value === null) setPoints([])
    else setPoints((old) => [...old.filter((p) => p.time < second).slice(-19), { time: second, value }])
  }, [value, second])
  if (points.length < 2) return null
  const peak = Math.max(1, ...points.map((p) => p.value))
  const line = points.map((p, i) => `${i * 50 / (points.length - 1)},${19 - 17 * p.value / peak}`).join(' ')
  return <svg viewBox="0 0 50 21" aria-hidden="true">
    <polygon points={`0,21 ${line} 50,21`} fill="currentColor" opacity=".14" />
    <polyline points={line} fill="none" stroke="currentColor" strokeWidth="1.6" />
  </svg>
}

const statsLine = /^[^\n]*?\/INFO\]\s*(?:\[[^\]\n]+\])?: (?:Dim [^\n]+: Mean tick time: .+ Mean TPS: |Overall: Mean tick time: .+ Mean TPS: |TPS from last |There are \d+ of a max of \d+ players online:)/

function LogLine({ line }: { line: string }) {
  const prefix = line.match(/^(?:(?:\d{4}-\d{2}-\d{2} )?\[?(\d{2}:\d{2}:\d{2})(?:[,.]\d+)?\]?\s*)(?:\[[^\]\n]+?\/)?(TRACE|DEBUG|INFO|WARN|ERROR|FATAL)\b/)
  const level = prefix?.[2]
  const tone = level === 'ERROR' || level === 'FATAL' ? 'failure' : level === 'WARN' ? 'warning'
    : /joined the game|Done \(/.test(line) ? 'success' : ''
  return <div className={`log-line ${tone}`}>
    {prefix ? <><time>{prefix[1]}</time>{' '}<span className="log-level">{level}</span>{' '}
      {line.slice(prefix[0].length).replace(/^\]\s*:?\s*/, '').trimStart()}</> : line}
  </div>
}

export function Console({ server, snapshot, onMinimize, onStop, stopping, minimized = false, error }: {
  server: Entry
  snapshot: ServerSnapshot
  onMinimize: () => void
  onStop: (force?: boolean) => void
  stopping: boolean
  minimized?: boolean
  error: string
}) {
  const log = useRef<HTMLDivElement>(null)
  const [auto, setAuto] = useState(true)
  const [showStats, setShowStats] = useState(false)
  const [cleared, setCleared] = useState(0)
  const [command, setCommand] = useState('')
  const [sending, setSending] = useState(false)
  const [logCopied, setLogCopied] = useState(false)
  const [copyError, setCopyError] = useState('')
  const [commandError, setCommandError] = useState('')
  const history = useRef<string[]>([])
  const index = useRef(0)
  const draft = useRef('')
  const { running, ready, players, maxPlayers, tps, cpu, memory, lines, totalLines } = snapshot
  const { passport } = server
  const firstLine = totalLines - lines.length
  const status = !running ? 'Остановлен' : stopping ? 'Ждём завершения Java…' : ready ? 'В сети' : 'Запуск…'
  const message = error || snapshot.error || commandError

  useEffect(() => {
    if (!minimized && auto && log.current) log.current.scrollTop = log.current.scrollHeight
  }, [auto, totalLines, minimized, showStats])

  function navigate(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || !['ArrowUp', 'ArrowDown'].includes(event.key)) return
    event.preventDefault()
    if (!index.current) draft.current = command
    index.current = Math.max(0, Math.min(history.current.length, index.current + (event.key === 'ArrowUp' ? 1 : -1)))
    setCommand(index.current ? history.current[history.current.length - index.current] : draft.current)
  }

  async function copyLog() {
    setLogCopied(false)
    setCopyError('')
    try {
      if (!navigator.clipboard?.write || typeof ClipboardItem === 'undefined') {
        throw new Error('Буфер обмена недоступен. Полный журнал находится в worldshelf.log.')
      }
      // WebKit requires the clipboard write to start during the click.
      const content = readServerLog(server.slug).then((text) => new Blob([text], { type: 'text/plain' }))
      const [copied, log] = await Promise.allSettled([
        (async () => navigator.clipboard.write([new ClipboardItem({ 'text/plain': content })]))(),
        content,
      ])
      if (log.status === 'rejected') throw log.reason
      if (copied.status === 'rejected') throw copied.reason
      setLogCopied(true)
    } catch (reason) {
      setCopyError(errorMessage(reason, 'Не удалось скопировать журнал.'))
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    const value = command.trim().replace(/^\//, '')
    if (!value || sending || stopping || !running) return
    setCommandError('')
    if (value === 'stop') {
      onStop()
      return
    }
    setSending(true)
    try {
      await sendCommand(value)
      history.current = [...history.current.slice(-49), value]
      index.current = 0
      setCommand('')
    } catch (reason) {
      setCommandError(errorMessage(reason, 'Не удалось отправить команду.'))
    } finally {
      setSending(false)
    }
  }

  return <section hidden={minimized} className="server-console" aria-label="Консоль сервера">
    <header>
      <Cover slug={server.slug} cover={server.cover} />
      <div>
        <div className="console-title"><h2>{passport.name}</h2>
          <span role="status" className={ready && running && !stopping ? 'success' : ''}>● {status}</span>
        </div>
        <small>{[passport.minecraft && 'Minecraft ' + passport.minecraft, formatLoader(passport.loader),
          passport.java && 'Java ' + passport.java].filter(Boolean).join(' · ')}</small>
      </div>
    </header>
    <dl>
      <div><dt>Игроки</dt><dd>{players ?? '—'}{maxPlayers != null && <small>/ {maxPlayers}</small>}</dd></div>
      <div title="Тактов в секунду по данным сервера"><dt>TPS</dt>
        <dd className={tps == null ? '' : tps < 15 ? 'failure' : tps < 19 ? 'warning' : 'success'}>
          {tps == null ? '—' : tps.toLocaleString('ru', { maximumFractionDigits: 2 })}
        </dd>
      </div>
      <div title="100% соответствует одному логическому ядру"><dt>CPU Java</dt>
        <dd>{cpu == null ? '—' : Math.round(cpu) + '%'}<Trend value={cpu} second={snapshot.uptime} /></dd></div>
      <div><dt>Память Java</dt>
        <dd>{memory == null ? '—' : formatSize(memory)}<Trend value={memory} second={snapshot.uptime} /></dd></div>
      <div><dt>Время работы</dt><dd>{uptime(snapshot.uptime)}</dd></div>
    </dl>
    <div className="console-tools">
      <b>Консоль</b>
      <button onClick={() => void copyLog()}>
        <span aria-live="polite">{logCopied ? '✓ Скопировано' : 'Копировать полный лог'}</span>
      </button>
      <button aria-pressed={showStats} onClick={() => setShowStats(!showStats)}>Строки статистики</button>
      <button aria-pressed={auto} onClick={() => setAuto(!auto)}>Автопрокрутка</button>
      <button onClick={() => setCleared(totalLines)} title="Очистить только экран">Очистить</button>
    </div>
    <div className="console-log" ref={log} role="log" tabIndex={0} aria-label="Вывод сервера">
      {lines.map((line, i) => firstLine + i >= cleared && (showStats || !statsLine.test(line)) && <LogLine key={firstLine + i} line={line} />)}
    </div>
    {running && <form onSubmit={submit}>
      <input aria-label="Команда сервера" placeholder="Введите команду…" autoComplete="off" spellCheck={false}
        readOnly={sending} disabled={stopping} value={command} onKeyDown={navigate}
        onChange={(event) => { setCommand(event.target.value); index.current = 0 }} />
      <button type="submit" disabled={!command.trim() || sending || stopping} aria-label="Отправить">↵</button>
    </form>}
    {copyError && <p role="alert">{copyError}</p>}
    {message && <p role="alert">{message}</p>}
    <footer>
      <small>{snapshot.address}</small>
      {!running && <button onClick={onMinimize}>Закрыть консоль</button>}
      {running && <button className="console-stop" onClick={() => {
        if (!stopping) onStop()
        else if (window.confirm('Завершить Java принудительно? Несохранённые изменения мира могут потеряться.')) onStop(true)
      }} aria-label={stopping ? 'Завершить принудительно' : 'Остановить сервер'}>
        {stopping ? 'Завершить принудительно' : 'Остановить'}
      </button>}
    </footer>
  </section>
}
