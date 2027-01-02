import { useEffect, useRef, useState, type FormEvent } from 'react'
import icon from '../../assets/worldshelf-icon.png'
import { chooseSource, deleteServer, errorMessage, getServer, importServer, listServers, saveServer, setFavorite, type Entry } from './api'
import { Cover } from './Cover'
import { countMods, countPlayers, countPlugins, formatLoader, formatSize, formatYears } from './format'
import { Icon } from './Icon'
import { Modal } from './Modal'

function cardMetadata({ passport }: Entry) {
  return [
    passport.minecraft,
    formatLoader(passport.loader),
    passport.mods?.length ? countMods(passport.mods.length) : '',
    passport.plugins?.length ? countPlugins(passport.plugins.length) : '',
  ].filter(Boolean).join(' · ')
}

function ImportDialog({ onClose, onImported }: {
  onClose: () => void
  onImported: (warnings: string[]) => void
}) {
  const [source, setSource] = useState<{ path: string; directory: boolean }>()
  const [name, setName] = useState('')
  const [modrinth, setModrinth] = useState(false)
  const [busy, setBusy] = useState<'picker' | 'import'>()
  const [error, setError] = useState('')

  async function pick(directory: boolean) {
    if (busy) return
    setBusy('picker')
    setError('')
    try {
      const result = await chooseSource(directory)
      if (typeof result === 'string') setSource({ path: result, directory })
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось выбрать источник.'))
    } finally {
      setBusy(undefined)
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (!source || busy) return
    setBusy('import')
    setError('')
    try {
      const result = await importServer(source.path, name, modrinth)
      onImported(result.warnings)
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось импортировать сервер.'))
    } finally {
      setBusy(undefined)
    }
  }

  return (
    <Modal title="Добавить сервер" onClose={onClose} busy={Boolean(busy)}>
      <form onSubmit={submit}>
        <div className="modal-body form">
          <div className="form-pair import-source">
            <button type="button" disabled={Boolean(busy)} aria-pressed={source?.directory === true} onClick={() => void pick(true)}>
              <Icon name="folder" /> Выбрать папку
            </button>
            <button type="button" disabled={Boolean(busy)} aria-pressed={source?.directory === false} onClick={() => void pick(false)}>
              <Icon name="zip" /> Выбрать ZIP
            </button>
          </div>
          <p className="muted source" role="status">{source?.path ?? 'Выберите источник. Оригинал останется на месте.'}</p>
          <label>Название (необязательно)
            <input value={name} onChange={(event) => setName(event.target.value)} disabled={busy === 'import'} />
          </label>
          <label className="check"><input type="checkbox" checked={modrinth} disabled={busy === 'import'}
            onChange={(event) => setModrinth(event.target.checked)} /> Искать сведения о модах в Modrinth</label>
          {busy === 'import' && <progress aria-label="Импорт сервера" />}
          {error && <p role="alert" className="notice">{error}</p>}
        </div>
        <div className="modal-footer">
          <button type="button" disabled={Boolean(busy)} onClick={onClose}>Отмена</button>
          <button className="primary" disabled={!source || Boolean(busy)}>{busy === 'import' ? 'Импортируем…' : 'Импортировать'}</button>
        </div>
      </form>
    </Modal>
  )
}

export function Library({ onSelect, selectedSlug, activeSlug, refresh = 0 }: {
  onSelect: (slug: string) => void
  selectedSlug?: string
  activeSlug?: string
  refresh?: number
}) {
  const [entries, setEntries] = useState<Entry[]>([])
  const [warnings, setWarnings] = useState<string[]>([])
  const [importWarnings, setImportWarnings] = useState<string[]>([])
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState('')
  const [favoriteError, setFavoriteError] = useState('')
  const [query, setQuery] = useState('')
  const [favorites, setFavorites] = useState(false)
  const [sortByName, setSortByName] = useState(false)
  const [list, setList] = useState(false)
  const [importOpen, setImportOpen] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const [reload, setReload] = useState(0)
  const [favoritePending, setFavoritePending] = useState<string[]>([])
  const menu = useRef<HTMLDivElement>(null)
  const menuButton = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    let current = true
    setLoading(true)
    setLoadError('')
    listServers().then((result) => {
      if (!current) return
      setEntries(result.servers)
      setWarnings(result.warnings)
    }).catch((reason) => {
      if (current) setLoadError(errorMessage(reason, 'Не удалось открыть архив.'))
    }).finally(() => {
      if (current) setLoading(false)
    })
    return () => { current = false }
  }, [reload, refresh])

  useEffect(() => {
    if (!menuOpen) return
    function dismiss(event: PointerEvent) {
      if (event.target instanceof Node && !menu.current?.contains(event.target)) setMenuOpen(false)
    }
    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        setMenuOpen(false)
        menuButton.current?.focus()
      }
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('keydown', escape)
    }
  }, [menuOpen])

  const [context, setContext] = useState<{ entry: Entry; x: number; y: number }>()
  const [action, setAction] = useState<{ entry: Entry; remove: boolean }>()
  const [name, setName] = useState('')
  const [actionError, setActionError] = useState('')
  const [busy, setBusy] = useState(false)
  const contextMenu = useRef<HTMLDivElement>(null)
  const contextTrigger = useRef<HTMLElement>(null)

  useEffect(() => {
    if (!context) return
    contextMenu.current?.querySelector('button')?.focus()
    function dismiss(event: Event) {
      if (!(event.target instanceof Node) || !contextMenu.current?.contains(event.target)) setContext(undefined)
    }
    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        setContext(undefined)
        contextTrigger.current?.focus()
      }
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('keydown', escape)
    }
  }, [context])

  function showActions(entry: Entry, x: number, y: number) {
    setContext({ entry, x: Math.max(8, Math.min(x, window.innerWidth - 218)),
      y: Math.max(8, Math.min(y, window.innerHeight - 166)) })
  }

  function beginAction(entry: Entry, remove: boolean) {
    setContext(undefined)
    setName(entry.passport.name)
    setActionError('')
    setAction({ entry, remove })
  }

  async function applyAction(event: FormEvent) {
    event.preventDefault()
    if (!action || busy) return
    const { entry, remove } = action
    setBusy(true)
    try {
      if (remove) {
        await deleteServer(entry.slug)
      } else {
        const detail = await getServer(entry.slug)
        await saveServer(entry.slug, { ...detail.passport, notes: detail.notes, name: name.trim() })
      }
      setAction(undefined)
      setReload((value) => value + 1)
    } catch (reason) {
      setActionError(errorMessage(reason, remove ? 'Не удалось удалить сервер.' : 'Не удалось переименовать сервер.'))
    } finally {
      setBusy(false)
    }
  }

  async function toggleFavorite(entry: Entry) {
    setFavoriteError('')
    setFavoritePending((pending) => [...pending, entry.slug])
    try {
      const updated = await setFavorite(entry.slug, !entry.favorite)
      setEntries((old) => old.map((item) => item.slug === updated.slug ? updated : item))
    } catch (reason) {
      setFavoriteError(errorMessage(reason, 'Не удалось изменить избранное.'))
    } finally {
      setFavoritePending((pending) => pending.filter((slug) => slug !== entry.slug))
    }
  }

  const search = query.trim().toLocaleLowerCase('ru')
  const visible = entries.filter((entry) => (
    (!favorites || entry.favorite) &&
    [entry.passport.name, cardMetadata(entry), formatYears(entry.passport.years)]
      .join(' ').toLocaleLowerCase('ru').includes(search)
  )).sort((a, b) => {
    const byName = a.passport.name.localeCompare(b.passport.name, 'ru', { numeric: true })
    const byYear = (b.passport.years?.to ?? -Infinity) - (a.passport.years?.to ?? -Infinity)
    return sortByName ? byName : byYear || byName
  })

  return (
    <div className="library page" hidden={Boolean(selectedSlug)}>
      <header className="library-header">
        <img className="brand-icon" src={icon} alt="" />
        <strong className="brand">Worldshelf</strong>
        <label className="search"><Icon name="search" />
          <input type="search" placeholder="Поиск серверов" aria-label="Поиск серверов"
            value={query} onChange={(event) => setQuery(event.target.value)} />
        </label>
        <button className="primary" onClick={() => setImportOpen(true)} disabled={loading}>
          <Icon name="plus" /> Добавить сервер
        </button>
        <div className="archive-actions" ref={menu}>
          <button ref={menuButton} className="icon-button" aria-label="Действия с архивом"
            aria-expanded={menuOpen} onClick={() => setMenuOpen(!menuOpen)}><Icon name="more" /></button>
          {menuOpen && <div className="archive-menu">
            <button disabled><Icon name="export" /> Экспорт архива</button>
            <small>Будет доступен на этапе 7.</small>
          </div>}
        </div>
      </header>
      <div className="library-toolbar">
        <nav className="tabs library-tabs" aria-label="Фильтр серверов">
          <button aria-pressed={!favorites} onClick={() => setFavorites(false)}>
            Все серверы <span>{entries.length}</span>
          </button>
          <button aria-pressed={favorites} onClick={() => setFavorites(true)}>
            Избранное <span>{entries.filter((entry) => entry.favorite).length}</span>
          </button>
        </nav>
        <button className="sort" onClick={() => setSortByName(!sortByName)}><Icon name="sort" /> {sortByName ? 'По имени' : 'По году'}</button>
        <div className="views" aria-label="Вид библиотеки" role="group">
          <button className="icon-button" aria-label="Сетка" aria-pressed={!list} onClick={() => setList(false)}><Icon name="grid" /></button>
          <button className="icon-button" aria-label="Список" aria-pressed={list} onClick={() => setList(true)}><Icon name="list" /></button>
        </div>
      </div>
      {loading && <p role="status" className="notice">Загрузка архива…</p>}
      {loadError && <div className="notice actions"><span role="alert">{loadError}</span>
        <button disabled={loading} onClick={() => setReload((value) => value + 1)}>Повторить</button>
      </div>}
      {favoriteError && <p role="alert" className="notice">{favoriteError}</p>}
      {[...warnings, ...importWarnings].map((warning, index) => <p role="status" className="notice" key={index}>{warning}</p>)}
      <main className={list ? 'library-grid list' : 'library-grid'}>
        {visible.map((entry) => (
          <article className="server-card" key={entry.slug} onContextMenu={(event) => {
            event.preventDefault()
            contextTrigger.current = event.currentTarget.querySelector('.card-link')
            showActions(entry, event.clientX, event.clientY)
          }}>
            <Cover slug={entry.slug} cover={entry.cover} />
            <div className="server-info">
              <div>
                <h2><button className="card-link" onClick={() => onSelect(entry.slug)} onKeyDown={(event) => {
                  if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return
                  event.preventDefault()
                  contextTrigger.current = event.currentTarget
                  const rect = event.currentTarget.getBoundingClientRect()
                  showActions(entry, rect.left, rect.bottom)
                }}>{entry.passport.name}</button></h2>
                <span className="muted">{cardMetadata(entry)}</span>
              </div>
              <footer className="server-stats">
                <span className="year">{formatYears(entry.passport.years)}</span>
                <span title={countPlayers(entry.passport.players?.length ?? 0)}>
                  <Icon name="players" /> {entry.passport.players?.length ?? 0}
                </span>
                <small>{formatSize(entry.bytes)}</small>
              </footer>
            </div>
            <button className="star icon-button" aria-label={`Сервер «${entry.passport.name}» в избранном`}
              aria-pressed={entry.favorite} disabled={favoritePending.includes(entry.slug) || loading}
              onClick={() => void toggleFavorite(entry)}><Icon name="star" /></button>
          </article>
        ))}
        {!visible.length && !loading && !loadError && (
          <p className="empty muted">{entries.length === 0 ? 'Архив пуст. Добавьте первый сервер.' :
            search ? 'Ничего не найдено.' : 'Нажмите звезду на обложке, чтобы добавить сервер в избранное.'}</p>
        )}
      </main>
      {context && <div ref={contextMenu} className="archive-menu card-menu" style={{ left: context.x, top: context.y }}
        role="group" aria-label={`Действия с сервером «${context.entry.passport.name}»`}>
        <button onClick={() => beginAction(context.entry, false)}><Icon name="edit" /> Переименовать</button>
        <button disabled title="Экспорт появится на этапе 7"><Icon name="export" /> Экспорт</button>
        <button disabled={context.entry.slug === activeSlug} onClick={() => beginAction(context.entry, true)}>Удалить сервер</button>
      </div>}
      {action && <Modal title={action.remove ? 'Удалить сервер?' : 'Переименовать сервер'} busy={busy}
        onClose={() => setAction(undefined)}>
        <form onSubmit={applyAction}>
          <div className="modal-body form">
            {action.remove ? <p>Архив сервера «{action.entry.passport.name}» и его рабочая копия мира будут удалены без возможности восстановления.</p>
              : <label>Название<input autoFocus required value={name} onChange={(event) => setName(event.target.value)} /></label>}
            {actionError && <p role="alert" className="notice">{actionError}</p>}
          </div>
          <div className="modal-footer">
            <button type="button" disabled={busy} onClick={() => setAction(undefined)}>Отмена</button>
            <button type="submit" className="primary" disabled={busy || (!action.remove && !name.trim())}>
              {action.remove ? 'Удалить навсегда' : 'Сохранить'}
            </button>
          </div>
        </form>
      </Modal>}
      {importOpen && <ImportDialog onClose={() => setImportOpen(false)} onImported={(messages) => {
        setImportOpen(false)
        setImportWarnings(messages)
        setReload((value) => value + 1)
      }} />}
    </div>
  )
}
