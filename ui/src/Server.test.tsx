import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { openUrl } from '@tauri-apps/plugin-opener'
import { invoke } from '@tauri-apps/api/core'
import type { Detail, Mod } from './api'
import App from './App'
import { Server } from './Server'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn().mockResolvedValue(undefined) }))
afterEach(cleanup)

const item: Mod = { file: 'example.jar', sha1: '', sha512: '' }
const detail: Detail = {
  slug: 'snow',
  passport: { schema: 1, name: 'Снежный сезон' },
  bytes: 42,
  favorite: false,
  notes: '',
  screenshots: [],
  files: [],
}

test.each([
  [false, false],
  [true, false],
  [false, true],
  [true, true],
])('показывает вкладки независимо от наличия модов (%s) и плагинов (%s)', async (hasMods, hasPlugins) => {
  vi.mocked(invoke).mockResolvedValue({
    ...detail,
    passport: { ...detail.passport, mods: hasMods ? [item] : undefined, plugins: hasPlugins ? [item] : undefined },
  })
  render(<Server onStarted={vi.fn()} onRestore={vi.fn()} slug="snow" onBack={vi.fn()} onSaved={vi.fn()} />)
  await screen.findByText('Снежный сезон')
  expect(screen.getByRole('tab', { name: 'История' })).toHaveAttribute('aria-selected', 'true')
  fireEvent.click(screen.getByRole('tab', { name: /^Моды/ }))
  if (!hasMods) expect(screen.getByText('Моды не найдены.')).toBeVisible()
  fireEvent.click(screen.getByRole('tab', { name: /^Плагины/ }))
  if (!hasPlugins) expect(screen.getByText('Плагины не найдены.')).toBeVisible()
})

test('сохраняет введённую заметку в форме при ошибке записи', async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'save_server') throw 'Ошибка записи'
    return detail
  })
  const onSaved = vi.fn()
  render(<Server onStarted={vi.fn()} onRestore={vi.fn()} slug="snow" onBack={vi.fn()} onSaved={onSaved} />)
  await screen.findByText('Снежный сезон')
  fireEvent.click(screen.getByRole('button', { name: 'Добавить заметку' }))
  fireEvent.change(screen.getByRole('textbox', { name: 'Заметки' }), { target: { value: 'Не потерять' } })
  fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Ошибка записи')
  expect(screen.getByDisplayValue('Не потерять')).toBeVisible()
  expect(onSaved).not.toHaveBeenCalled()
  expect(invoke).toHaveBeenCalledWith('save_server', {
    payload: { slug: 'snow', edit: expect.objectContaining({ notes: 'Не потерять' }) },
  })
})

test('требует согласия с EULA и отдельного разрешения на загрузку Java', async () => {
  let started = false
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'inspect_launch') return { java: 17, installed: false, launchers: ['server.jar'], directory: 'runs/snow' }
    if (command === 'get_server') return detail
    if (command === 'list_servers') return { servers: [detail], warnings: [] }
    if (command === 'launch_server') started = true
    if (command === 'server_snapshot' && started) return {
      slug: 'snow', running: true, ready: true, error: null, lines: ['Done'], totalLines: 1,
      uptime: 15, tps: 19.8, players: 2, maxPlayers: 20, cpu: 12, memory: 1000000, address: null,
    }
  })
  render(<App />)
  fireEvent.click(await screen.findByRole('button', { name: 'Снежный сезон' }))
  fireEvent.click(await screen.findByRole('button', { name: 'Запустить' }))
  const start = await screen.findByRole('button', { name: 'Запустить сервер' })
  expect(start).toBeDisabled()
  fireEvent.click(screen.getByLabelText(/Я принимаю/))
  expect(start).toBeDisabled()
  fireEvent.click(screen.getByLabelText(/Скачать Temurin/))
  fireEvent.click(start)
  expect(await screen.findByRole('button', { name: 'Остановить сервер' })).toBeEnabled()
  expect(invoke).toHaveBeenCalledWith('launch_server', {
    payload: { slug: 'snow', launcher: 'server.jar', eula: true, download: true },
  })
  fireEvent.click(screen.getByRole('button', { name: 'Полка' }))
  fireEvent.click(screen.getByRole('button', { name: 'Консоль' }))
  expect(await screen.findByRole('region', { name: 'Консоль сервера' })).toBeVisible()
  fireEvent.click(screen.getByRole('button', { name: 'Остановить сервер' }))
  expect(invoke).toHaveBeenCalledWith('stop_server')
})

test('листит скриншоты с клавиатуры сразу после открытия окна', async () => {
  vi.mocked(invoke).mockImplementation(async (command) => command === 'get_server'
    ? { ...detail, screenshots: ['one.png', 'two.png'] } : 'data:image/png;base64,Zm9v')
  render(<Server onStarted={vi.fn()} onRestore={vi.fn()} slug="snow" onBack={vi.fn()} onSaved={vi.fn()} />)
  fireEvent.click(await screen.findByRole('button', { name: 'Открыть скриншот one.png' }))
  fireEvent.keyDown(screen.getByRole('button', { name: 'Закрыть окно' }), { key: 'ArrowLeft' })
  expect(await screen.findByRole('dialog', { name: 'two.png' })).toBeVisible()
  fireEvent.click(screen.getByRole('button', { name: 'Следующий скриншот' }))
  expect(await screen.findByRole('dialog', { name: 'one.png' })).toBeVisible()
})

test.each([['Hangar', 'hangar'], ['Modrinth', 'modrinth']])(
  'ищет плагин в %s и показывает результаты отдельно от источника файла', async (label, catalog) => {
  vi.mocked(invoke).mockImplementation(async (command) => command === 'get_server'
    ? { ...detail, passport: { ...detail.passport, plugins: [{ ...item, name: 'WorldEdit' }] } }
    : [{ name: 'WorldEdit', url: 'https://hangar.papermc.io/EngineHub/WorldEdit' }])
  render(<Server slug="snow" onStarted={vi.fn()} onRestore={vi.fn()} onBack={vi.fn()} onSaved={vi.fn()} />)
  fireEvent.click(await screen.findByRole('tab', { name: /^Плагины/ }))
  fireEvent.click(screen.getByRole('button', { name: label }))
  expect(invoke).toHaveBeenCalledWith('search_plugins', { catalog, name: 'WorldEdit' })
  fireEvent.click(await screen.findByRole('link', { name: 'WorldEdit' }))
  expect(openUrl).toHaveBeenCalledWith('https://hangar.papermc.io/EngineHub/WorldEdit')
})

test('удаляет сервер только после подтверждения и возвращает на полку', async () => {
  const onBack = vi.fn()
  vi.mocked(invoke).mockImplementation(async (command) => command === 'get_server' ? detail : undefined)
  render(<Server slug="snow" onStarted={vi.fn()} onRestore={vi.fn()} onBack={onBack} onSaved={vi.fn()} />)
  fireEvent.click(await screen.findByRole('button', { name: 'Удалить сервер' }))
  expect(invoke).not.toHaveBeenCalledWith('delete_server', expect.anything())
  fireEvent.click(screen.getByRole('button', { name: 'Удалить навсегда' }))
  expect(invoke).toHaveBeenCalledWith('delete_server', { payload: { slug: 'snow' } })
  expect(await screen.findByRole('dialog')).toBeVisible()
  expect(onBack).toHaveBeenCalledOnce()
})

test('показывает архивные файлы в раскрываемых папках', async () => {
  vi.mocked(invoke).mockResolvedValue({
    ...detail,
    files: [{ path: 'server/world/region/r.0.0.mca', bytes: 42 }, { path: 'server/server.jar', bytes: 1024 }],
  })
  render(<Server onStarted={vi.fn()} onRestore={vi.fn()} slug="snow" onBack={vi.fn()} onSaved={vi.fn()} />)
  fireEvent.click(await screen.findByRole('tab', { name: 'Файлы' }))
  expect(screen.getByText('server.jar')).toBeVisible()
  expect(screen.getByText('world').closest('details')).not.toHaveAttribute('open')
  fireEvent.click(screen.getByText('world'))
  fireEvent.click(screen.getByText('region'))
  expect(screen.getByText('region').closest('details')).toHaveAttribute('open')
  expect(screen.getByText('r.0.0.mca')).toBeInTheDocument()
})
