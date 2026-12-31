import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import type { Detail, Mod } from './api'
import { Server } from './Server'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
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
])('показывает вкладки при наличии модов (%s) и плагинов (%s)', async (hasMods, hasPlugins) => {
  vi.mocked(invoke).mockResolvedValue({
    ...detail,
    passport: { ...detail.passport, mods: hasMods ? [item] : undefined, plugins: hasPlugins ? [item] : undefined },
  })
  render(<Server slug="snow" onBack={vi.fn()} onSaved={vi.fn()} />)
  await screen.findByText('Снежный сезон')
  expect(!!screen.queryByText('Моды')).toBe(hasMods)
  expect(!!screen.queryByText('Плагины')).toBe(hasPlugins)
  expect(screen.getByRole('tab', { name: 'История' })).toHaveAttribute('aria-selected', 'true')
})

test('сохраняет введённую заметку в форме при ошибке записи', async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'save_server') throw 'Ошибка записи'
    return detail
  })
  const onSaved = vi.fn()
  render(<Server slug="snow" onBack={vi.fn()} onSaved={onSaved} />)
  await screen.findByText('Снежный сезон')
  fireEvent.click(screen.getByRole('button', { name: 'Добавить заметку' }))
  fireEvent.change(screen.getByLabelText('Заметки'), { target: { value: 'Не потерять' } })
  fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Ошибка записи')
  expect(screen.getByDisplayValue('Не потерять')).toBeVisible()
  expect(onSaved).not.toHaveBeenCalled()
  expect(invoke).toHaveBeenCalledWith('save_server', {
    payload: { slug: 'snow', edit: expect.objectContaining({ notes: 'Не потерять' }) },
  })
})

test('требует согласия с EULA и отдельного разрешения на загрузку Java', async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'inspect_launch') return { java: 17, installed: false, launchers: ['server.jar'], directory: 'runs/snow' }
    if (command === 'get_server') return detail
  })
  render(<Server slug="snow" onBack={vi.fn()} onSaved={vi.fn()} />)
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
})
