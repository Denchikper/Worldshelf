import { useRef, useState, type FormEvent } from 'react'
import { errorMessage, saveServer, type Detail, type Edit } from './api'
import { Modal } from './Modal'

export type PassportSection = 'passport' | 'ending' | 'notes'

const titles: Record<PassportSection, string> = {
  passport: 'Править паспорт',
  ending: 'Изменить историю',
  notes: 'Редактировать заметки',
}

export function PassportForm({ detail, section, onClose, onSaved }: {
  detail: Detail
  section: PassportSection
  onClose: () => void
  onSaved: (detail: Detail) => void
}) {
  const { passport, notes: originalNotes } = detail
  const [name, setName] = useState(passport.name)
  const [minecraft, setMinecraft] = useState(passport.minecraft ?? '')
  const [loaderKind, setLoaderKind] = useState(passport.loader?.kind ?? '')
  const [loaderVersion, setLoaderVersion] = useState(passport.loader?.version ?? '')
  const [java, setJava] = useState(passport.java?.toString() ?? '')
  const [from, setFrom] = useState(passport.years?.from.toString() ?? '')
  const [to, setTo] = useState(passport.years?.to.toString() ?? '')
  const [players, setPlayers] = useState(() => (passport.players ?? []).map((player, key) => ({ ...player, key })))
  const nextPlayer = useRef(players.length)
  const [ending, setEnding] = useState(passport.ending ?? '')
  const [notes, setNotes] = useState(originalNotes)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  function updatePlayer(key: number, field: 'name' | 'uuid', value: string) {
    setPlayers((old) => old.map((player) => player.key === key ? { ...player, [field]: value } : player))
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (busy) return
    const edit: Edit = {
      name: passport.name,
      minecraft: passport.minecraft,
      loader: passport.loader,
      java: passport.java,
      years: passport.years,
      players: passport.players ?? [],
      ending: passport.ending,
      notes: originalNotes,
    }
    if (section === 'passport') {
      if (!name.trim()) {
        setError('Введите название сервера.')
        return
      }
      if (!loaderKind.trim() && loaderVersion.trim()) {
        setError('Укажите загрузчик для введённой версии.')
        return
      }
      if (from && to && Number(from) > Number(to)) {
        setError('Год окончания должен быть не раньше года начала.')
        return
      }
      if (players.some((player) => !player.uuid.trim() && player.name?.trim())) {
        setError('Укажите UUID для каждого игрока с именем.')
        return
      }
      edit.name = name === passport.name ? name : name.trim()
      if (minecraft !== (passport.minecraft ?? '')) edit.minecraft = minecraft.trim() || undefined
      if (loaderKind !== (passport.loader?.kind ?? '') || loaderVersion !== (passport.loader?.version ?? '')) {
        edit.loader = loaderKind.trim() ? { kind: loaderKind.trim(), version: loaderVersion.trim() || undefined } : undefined
      }
      edit.java = java === '' ? undefined : Number(java)
      edit.years = from || to ? { from: Number(from || to), to: Number(to || from) } : undefined
      edit.players = players.filter((player) => player.uuid.trim()).map((player) => {
        const original = passport.players?.[player.key]
        return {
          uuid: player.uuid === original?.uuid ? player.uuid : player.uuid.trim(),
          name: player.name === original?.name ? player.name : player.name?.trim() || undefined,
        }
      })
    }
    if (section === 'ending' && ending !== (passport.ending ?? '')) edit.ending = ending.trim() ? ending : undefined
    if (section === 'notes') edit.notes = notes

    setBusy(true)
    setError('')
    try {
      onSaved(await saveServer(detail.slug, edit))
    } catch (reason) {
      setError(errorMessage(reason, 'Не удалось сохранить паспорт.'))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Modal title={titles[section]} onClose={onClose} busy={busy}>
      <form className="form" onSubmit={submit}>
        <fieldset className="passport-fields" disabled={busy}>
          {section === 'passport' && <>
            <label>Название<input required value={name} onChange={(event) => setName(event.target.value)} /></label>
            <div className="form-pair">
              <label>Minecraft<input value={minecraft} onChange={(event) => setMinecraft(event.target.value)} /></label>
              <label>Java<input type="number" min={0} max={255} step={1} value={java} onChange={(event) => setJava(event.target.value)} /></label>
            </div>
            <div className="form-pair">
              <label>Загрузчик<input value={loaderKind} onChange={(event) => setLoaderKind(event.target.value)} /></label>
              <label>Версия загрузчика<input value={loaderVersion} onChange={(event) => setLoaderVersion(event.target.value)} /></label>
            </div>
            <div className="form-pair">
              <label>Год начала<input type="number" min={-2147483648} max={2147483647} step={1} value={from} onChange={(event) => setFrom(event.target.value)} /></label>
              <label>Год окончания<input type="number" min={-2147483648} max={2147483647} step={1} value={to} onChange={(event) => setTo(event.target.value)} /></label>
            </div>
            <div className="player-fields">
              <h3>Игроки</h3>
              {players.map((player, index) => (
                <div className="player-fields-row" key={player.key}>
                  <label>Имя<input value={player.name ?? ''} onChange={(event) => updatePlayer(player.key, 'name', event.target.value)} /></label>
                  <label>UUID<input value={player.uuid} onChange={(event) => updatePlayer(player.key, 'uuid', event.target.value)} /></label>
                  <button type="button" aria-label={`Удалить игрока ${index + 1}`}
                    onClick={() => setPlayers((old) => old.filter((item) => item.key !== player.key))}>Удалить</button>
                </div>
              ))}
              <button type="button" className="ghost" onClick={() => {
                const key = nextPlayer.current++
                setPlayers((old) => [...old, { uuid: '', key }])
              }}>Добавить игрока</button>
            </div>
          </>}
          {section === 'ending' && (
            <label>Чем всё кончилось<textarea rows={6} value={ending} onChange={(event) => setEnding(event.target.value)} /></label>
          )}
          {section === 'notes' && (
            <label>Заметки<textarea rows={6} value={notes} onChange={(event) => setNotes(event.target.value)} /></label>
          )}
        </fieldset>
        {error && <p role="alert" className="notice">{error}</p>}
        <div className="actions dialog-actions">
          <button type="button" onClick={onClose} disabled={busy}>Отмена</button>
          <button className="primary" disabled={busy}>{busy ? 'Сохраняем…' : 'Сохранить'}</button>
        </div>
      </form>
    </Modal>
  )
}
