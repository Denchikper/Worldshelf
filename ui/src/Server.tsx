import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { deleteServer, searchPlugins, addScreenshot, chooseScreenshot, errorMessage, getServer, openWorkingFolder, readScreenshot, type Detail, type Mod, type Side } from './api'
import { Cover } from './Cover'
import { CoverDialog } from './CoverDialog'
import { countFiles, countMods, countPlayers, countPlugins, formatLoader, formatSize, formatYears } from './format'
import { FileTree } from './FileTree'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { ExternalLink } from './ExternalLink'
import { Launch, type LaunchProps } from './Launch'
import { PassportForm, type PassportSection } from './PassportForm'

const sides: Record<Side | 'unknown', string> = {
  client: 'Клиент',
  server: 'Сервер',
  both: 'Оба',
  unknown: 'Не указана',
}
type SideFilter = 'all' | keyof typeof sides
const sideFilters = Object.entries({ all: 'Все', ...sides }) as [SideFilter, string][]

function Card({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="detail-card">
      <div className="card-heading"><h2>{title}</h2>{action}</div>
      {children}
    </section>
  )
}

function Screenshot({ slug, name, onOpen }: {
  slug: string
  name: string
  onOpen: (name: string, url?: string) => void
}) {
  const [url, setUrl] = useState('')
  useEffect(() => {
    let current = true
    readScreenshot(slug, name).then((image) => {
      if (current) setUrl(image)
    }).catch(() => {
      if (current) setUrl('')
    })
    return () => { current = false }
  }, [slug, name])
  return (
    <button className="screenshot" title={name} aria-label={`Открыть скриншот ${name}`}
      onClick={() => onOpen(name, url || undefined)}>
      {url ? <img alt="" src={url} /> : <span>{name}</span>}
    </button>
  )
}

function Gallery({ slug, screenshots, onAdded }: {
  slug: string
  screenshots: string[]
  onAdded: (name: string) => void
}) {
  const [limit, setLimit] = useState(6)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [preview, setPreview] = useState<{ name: string; url?: string; error?: string }>()
  const previewRequest = useRef(0)

  async function add() {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      const source = await chooseScreenshot()
      if (typeof source !== 'string') return
      const name = await addScreenshot(slug, source)
      if (screenshots.length >= limit) setLimit(screenshots.length + 1)
      onAdded(name)
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось добавить скриншот.'))
    } finally {
      setBusy(false)
    }
  }

  async function openPreview(name: string, url?: string) {
    const request = ++previewRequest.current
    setPreview({ name, url })
    if (url) return
    try {
      const result = await readScreenshot(slug, name)
      if (request === previewRequest.current) setPreview({ name, url: result })
    } catch (reason) {
      if (request === previewRequest.current) setPreview({ name, error: errorMessage(reason, 'Не удалось открыть скриншот.') })
    }
  }

  const index = preview ? screenshots.indexOf(preview.name) : -1

  function movePreview(offset: number) {
    void openPreview(screenshots[(index + offset + screenshots.length) % screenshots.length])
  }

  function closePreview() {
    previewRequest.current++
    setPreview(undefined)
  }

  return (
    <Card title="Скриншоты" action={
      <button className="ghost" disabled={busy} onClick={() => void add()}><Icon name="plus" /> Добавить</button>
    }>
      {error && <p className="notice" role="alert">{error}</p>}
      {screenshots.length === 0 && <p className="muted">Скриншоты ещё не добавлены.</p>}
      <div className="screenshots">
        {screenshots.slice(0, limit).map((name) => <Screenshot key={name} name={name} slug={slug} onOpen={openPreview} />)}
      </div>
      {screenshots.length > limit && <button className="ghost" onClick={() => setLimit(limit + 6)}>Показать ещё</button>}
      {preview && <div className="viewer" onKeyDown={(event) => {
        if (event.key === 'ArrowLeft') movePreview(-1)
        if (event.key === 'ArrowRight') movePreview(1)
      }}>
        <Modal wide title={preview.name} onClose={closePreview}>
          {preview.url && <img className="screenshot-preview" alt={preview.name} src={preview.url} />}
          {preview.error && <p role="alert" className="notice">{preview.error}</p>}
          {!preview.url && !preview.error && <p role="status">Загрузка скриншота…</p>}
          <div className="modal-footer">
            <span className="muted" aria-live="polite">{index + 1} из {screenshots.length}</span>
            {screenshots.length > 1 && <>
              <button aria-label="Предыдущий скриншот" onClick={() => movePreview(-1)}><Icon name="back" /></button>
              <button aria-label="Следующий скриншот" onClick={() => movePreview(1)}><Icon name="forward" /></button>
            </>}
            <button onClick={closePreview}>Закрыть</button>
          </div>
        </Modal>
      </div>}
    </Card>
  )
}

function Components({ items, mods = false }: { items: Mod[]; mods?: boolean }) {
  const [lookup, setLookup] = useState<{ catalog: 'hangar' | 'modrinth'; name: string }>()
  const [filter, setFilter] = useState<SideFilter>('all')
  const visible = filter === 'all' ? items : items.filter((item) => (item.side ?? 'unknown') === filter)
  return (
    <>
      {mods && items.length > 0 && <div className="side-filters actions" role="group" aria-label="Сторона мода">
        {sideFilters.map(([value, name]) => (
          <button key={value} aria-pressed={filter === value} onClick={() => setFilter(value)}>
            {name} · {value === 'all' ? items.length : items.filter((item) => (item.side ?? 'unknown') === value).length}
          </button>
        ))}
      </div>}
      <div className="detail-card table-wrap">
        {visible.length ? <table>
          <thead><tr><th>{mods ? 'Мод' : 'Плагин'}</th><th>Версия</th>{mods && <th>Сторона</th>}<th>Файл</th><th>Источник</th>{!mods && <th>Поиск по названию</th>}</tr></thead>
          <tbody>{visible.map((item) => (
            <tr key={item.file}>
              <td>{item.name || item.id || item.file.split('/').at(-1)}</td>
              <td>{item.version || '—'}</td>
              {mods && <td><span className={`side ${item.side ?? 'unknown'}`}>{sides[item.side ?? 'unknown']}</span></td>}
              <td className="muted file-path">{item.file}</td>
              <td className="muted">{item.modrinth ? 'Modrinth' : 'Архив'}</td>
              {!mods && <td><div className="actions">
                {(['hangar', 'modrinth'] as const).map((catalog) => <button key={catalog}
                  onClick={() => setLookup({ catalog, name: item.name || item.id || item.file.split('/').at(-1)!.replace(/\.jar$/i, '') })}>
                  {catalog === 'hangar' ? 'Hangar' : 'Modrinth'}
                </button>)}
              </div></td>}
            </tr>
          ))}</tbody>
        </table> : <p className="muted">{items.length ? 'Нет модов с выбранной стороной.' : mods ? 'Моды не найдены.' : 'Плагины не найдены.'}</p>}
      </div>
      {lookup && <PluginLookup {...lookup} onClose={() => setLookup(undefined)} />}
    </>
  )
}

function PluginLookup({ catalog, name, onClose }: {
  catalog: 'hangar' | 'modrinth'; name: string; onClose: () => void
}) {
  const [results, setResults] = useState<Awaited<ReturnType<typeof searchPlugins>>>()
  const [error, setError] = useState('')
  useEffect(() => {
    let current = true
    searchPlugins(catalog, name).then((value) => {
      if (current) setResults(value)
    }).catch((reason) => {
      if (current) setError(errorMessage(reason, 'Каталог недоступен.'))
    })
    return () => { current = false }
  }, [catalog, name])

  return <Modal title={catalog === 'hangar' ? 'Поиск в Hangar' : 'Поиск в Modrinth'} onClose={onClose}>
    <div className="modal-body form">
      <p>Поиск по названию «{name}». Файл и версия не сверялись.</p>
      {error ? <p role="alert" className="notice">{error}</p> :
        !results ? <p role="status">Ищем проекты…</p> :
          results.length === 0 ? <p>Проекты не найдены.</p> :
            <ul>{results.map((project) => <li key={project.url}>
              <ExternalLink url={project.url}>{project.name}</ExternalLink>
            </li>)}</ul>}
    </div>
    <div className="modal-footer"><button onClick={onClose}>Закрыть</button></div>
  </Modal>
}

const tabNames = { history: 'История', mods: 'Моды', plugins: 'Плагины', client: 'Клиент', files: 'Файлы', console: 'Консоль' }
type Tab = keyof typeof tabNames

export function Server({ slug, onBack, onSaved, onReady, consoleSlot, consoleMinimized, ...launch }: { slug: string; onBack: () => void; onSaved: () => void; onReady?: (slug: string) => void; consoleSlot?: (node: HTMLDivElement | null) => void; consoleMinimized?: boolean } & LaunchProps) {
  const [deleting, setDeleting] = useState(false)
  const [deleteBusy, setDeleteBusy] = useState(false)
  const [deleteError, setDeleteError] = useState('')
  const [folderError, setFolderError] = useState('')
  const [detail, setDetail] = useState<Detail>()
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState('')
  const [reload, setReload] = useState(0)
  const hasSession = launch.activeSlug === slug
  const [tab, setTab] = useState<Tab>(hasSession ? 'console' : 'history')

  useEffect(() => {
    if (hasSession && !consoleMinimized) setTab('console')
  }, [hasSession, consoleMinimized])
  const [choosingCover, setChoosingCover] = useState(false)
  const [editor, setEditor] = useState<PassportSection>()

  useEffect(() => {
    let current = true
    setLoading(true)
    setLoadError('')
    getServer(slug).then((result) => {
      if (current) setDetail(result)
    }).catch((reason) => {
      if (current) setLoadError(errorMessage(reason, 'Не удалось открыть сервер.'))
    }).finally(() => {
      if (current) setLoading(false)
    })
    return () => { current = false }
  }, [slug, reload, hasSession])

  useLayoutEffect(() => {
    if (detail || loadError) onReady?.(slug)
  }, [detail, loadError, onReady, slug])

  const back = <button className="back-to-shelf" onClick={onBack}><Icon name="back" /> Полка</button>
  if (!detail) return (
    <main className="page detail">
      <div className="detail-top">{back}</div>
      {loading && <p role="status" className="notice">Загрузка сервера…</p>}
      {loadError && <div className="notice actions"><span role="alert">{loadError}</span>
        <button onClick={() => setReload((value) => value + 1)}>Повторить</button>
      </div>}
    </main>
  )

  const { passport, bytes, screenshots, files, notes } = detail
  const { mods = [], plugins = [], players = [] } = passport
  const metadata = [passport.minecraft, formatLoader(passport.loader), passport.java !== undefined ? `Java ${passport.java}` : '', formatYears(passport.years)]
  const tabs: Tab[] = ['history', 'console', 'mods', 'plugins', 'client', 'files']

  function moveTab(event: KeyboardEvent, selected: Tab) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return
    const enabled = tabs.filter((id) => id !== 'client')
    const offset = event.key === 'ArrowLeft' ? -1 : 1
    const index = event.key === 'Home' ? 0 : event.key === 'End' ? enabled.length - 1 :
      (enabled.findIndex((id) => id === selected) + offset + enabled.length) % enabled.length
    const next = enabled[index]
    event.preventDefault()
    setTab(next)
    document.getElementById(`tab-${next}`)?.focus()
  }

  return (
    <main className="page detail">
      <div className="detail-top">
        {back}
        <div className="actions hero-actions">
          <Launch server={detail} {...launch} onRestore={() => {
            setTab('console')
            launch.onRestore()
          }} />
          <button className="ghost icon-button" aria-label="Редактировать сведения" title="Редактировать сведения"
            aria-haspopup="dialog" onClick={() => setEditor('passport')}><Icon name="edit" /></button>
          <button className="ghost icon-button" disabled aria-label="Экспорт" title="Экспорт появится на этапе 7"><Icon name="export" /></button>
          <button className="ghost icon-button delete-server" aria-label="Удалить сервер" title="Удалить сервер"
            aria-haspopup="dialog" disabled={launch.activeSlug === slug} onClick={() => {
            setDeleteError('')
            setDeleting(true)
          }}><Icon name="trash" /></button>
        </div>
      </div>
      <section className="hero">
        <button className="change-cover" onClick={() => setChoosingCover(true)} aria-haspopup="dialog">
          <Cover slug={slug} cover={detail.cover} />
          <span>Сменить обложку</span>
        </button>
        <div className="hero-info">
          <h1>{passport.name}</h1>
          <p className="detail-meta muted">{metadata.filter(Boolean).join(' · ')}</p>
          <div className="facts muted">
            {mods.length > 0 && <span>{countMods(mods.length)}</span>}
            {plugins.length > 0 && <span>{countPlugins(plugins.length)}</span>}
            <span>{countPlayers(players.length)}</span>
            <span>{formatSize(bytes)}</span>
          </div>
        </div>
      </section>
      <div className="tabs detail-tabs" role="tablist" aria-label="Разделы сервера">
        {tabs.map((id) => (
          <button key={id} role="tab" id={`tab-${id}`} aria-controls={id === 'client' ? undefined : 'server-panel'}
            aria-selected={tab === id} disabled={id === 'client'} tabIndex={tab === id ? 0 : -1}
            onClick={() => { setTab(id); if (id === 'console' && hasSession) launch.onRestore() }} onKeyDown={(event) => moveTab(event, id)}>
            <span className="tab-name">{tabNames[id]}</span>
            {id === 'mods' && <span>{mods.length}</span>}
            {id === 'plugins' && <span>{plugins.length}</span>}
          </button>
        ))}
      </div>
      <div className="detail-panel" role="tabpanel" id="server-panel" aria-labelledby={`tab-${tab}`} tabIndex={0}>
        <div hidden={tab !== 'console'}>
          <div ref={consoleSlot} />
          {!hasSession && <p className="notice">Консоль появится после запуска сервера.</p>}
        </div>
        {tab === 'history' && <div className="history-grid">
          <div>
            <Card title="Чем всё кончилось" action={<button className="ghost" onClick={() => setEditor('ending')}>Изменить</button>}>
              <p className={passport.ending ? 'prose ending' : 'muted'}>{passport.ending || 'История пока не записана.'}</p>
            </Card>
            <Card title="Заметки" action={
              <button className="ghost" onClick={() => setEditor('notes')}>
                {!notes && <Icon name="plus" />}{notes ? 'Изменить заметки' : 'Добавить заметку'}
              </button>
            }>
              <p className={notes ? 'prose' : 'muted'}>{notes || 'Заметок пока нет.'}</p>
            </Card>
            <Gallery slug={slug} screenshots={screenshots} onAdded={(name) => {
              setDetail((current) => current && { ...current, screenshots: [...new Set([...current.screenshots, name])].sort() })
            }} />
          </div>
          <aside>
            <Card title="Кто играл">
              {players.length ? <ul className="players">
                {players.map((player, index) => (
                  <li key={`${player.uuid}-${index}`} title={player.uuid}>
                    <span className="player-icon" aria-hidden="true"><Icon name="players" /></span>
                    {player.name || player.uuid}
                  </li>
                ))}
              </ul> : <p className="muted">Список игроков пуст.</p>}
            </Card>
            <Card title="Паспорт" action={<button className="ghost" onClick={() => setEditor('passport')}>Править</button>}>
              <dl className="passport">
                <dt>Minecraft</dt><dd>{passport.minecraft || '—'}</dd>
                <dt>Загрузчик</dt><dd>{formatLoader(passport.loader) || '—'}</dd>
                <dt>Java</dt><dd>{passport.java ?? '—'}</dd>
                <dt>Годы</dt><dd>{formatYears(passport.years) || '—'}</dd>
                <dt>Папка</dt><dd>servers/{slug}</dd>
              </dl>
            </Card>
          </aside>
        </div>}
        {tab === 'mods' && <Components key="mods" items={mods} mods />}
        {tab === 'plugins' && <Components key="plugins" items={plugins} />}
        {tab === 'files' && (
          <Card title={detail.working_copy ? "Файлы рабочей копии" : "Файлы архива"} action={<div className="actions">
            <span className="muted">{formatSize(files.reduce((sum, file) => sum + file.bytes, 0))} · {countFiles(files.length)}</span>
            {detail.working_copy && <button onClick={async () => {
              setFolderError('')
              try {
                await openWorkingFolder(slug)
              } catch (reason) {
                setFolderError(errorMessage(reason, 'Не удалось открыть рабочую папку.'))
              }
            }}><Icon name="folder" /> Открыть рабочую папку</button>}
          </div>}>
            {folderError && <p role="alert" className="notice">{folderError}</p>}
            {files.length || detail.directories?.length ? <FileTree files={files} directories={detail.directories} /> : <p className="muted">В этой папке нет файлов.</p>}
          </Card>
        )}
      </div>
      {deleting && <Modal title="Удалить сервер?" busy={deleteBusy} onClose={() => setDeleting(false)}>
        <div className="modal-body">
          <p>Архив сервера «{passport.name}» и его рабочая копия мира будут удалены без возможности восстановления.</p>
          {deleteError && <p role="alert" className="notice">{deleteError}</p>}
        </div>
        <div className="modal-footer">
          <button disabled={deleteBusy} onClick={() => setDeleting(false)}>Отмена</button>
          <button className="primary" disabled={deleteBusy} onClick={async () => {
            setDeleteBusy(true)
            try {
              await deleteServer(slug)
              onBack()
            } catch (reason) {
              setDeleteError(errorMessage(reason, 'Не удалось удалить сервер.'))
              setDeleteBusy(false)
            }
          }}>Удалить навсегда</button>
        </div>
      </Modal>}
      {choosingCover && <CoverDialog slug={slug} cover={detail.cover} onClose={() => setChoosingCover(false)}
        onSaved={(cover) => {
          setDetail((current) => current && { ...current, cover })
          setChoosingCover(false)
          onSaved()
        }} />}
      {editor && <PassportForm detail={detail} section={editor} onClose={() => setEditor(undefined)} onSaved={(saved) => {
        setDetail((current) => ({
          ...saved,
          screenshots: [...new Set([...saved.screenshots, ...(current?.screenshots ?? [])])].sort(),
        }))
        setEditor(undefined)
        onSaved()
      }} />}
    </main>
  )
}
