import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import App from './App'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }))
afterEach(cleanup)

test('ищет по карточкам, показывает избранное и отменяет выбор ZIP', async () => {
  const importServer = vi.fn()
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'import_server') return importServer()
    return {
      servers: [
        { slug: 'snow', passport: { name: 'Снег' }, bytes: 42, favorite: true },
        { slug: 'desert', passport: { name: 'Пустыня' }, bytes: 84, favorite: false },
      ],
      warnings: [],
    }
  })
  vi.mocked(open).mockResolvedValue(null)
  render(<App />)
  await screen.findByText('Пустыня')
  fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'снег' } })
  expect(screen.queryByText('Пустыня')).toBeNull()

  fireEvent.change(screen.getByRole('searchbox'), { target: { value: '' } })
  fireEvent.click(screen.getByRole('button', { name: /^Избранное/ }))
  expect(screen.getByText('Снег')).toBeVisible()
  expect(screen.queryByText('Пустыня')).toBeNull()

  fireEvent.click(screen.getByRole('button', { name: 'Добавить сервер' }))
  fireEvent.click(screen.getByRole('button', { name: 'Выбрать ZIP' }))
  await waitFor(() => expect(screen.getByRole('button', { name: 'Выбрать ZIP' })).toBeEnabled())
  expect(open).toHaveBeenCalledWith(expect.objectContaining({ filters: [{ name: 'ZIP', extensions: ['zip'] }] }))
  expect(importServer).not.toHaveBeenCalled()
})

test('передаёт выбранные каталоги при импорте', async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'import_server') return { slug: 'snow', warnings: [] }
    if (command === 'list_servers') return { servers: [], warnings: [] }
    return null
  })
  vi.mocked(open).mockResolvedValue('/tmp/server.zip')
  render(<App />)
  fireEvent.click(await screen.findByRole('button', { name: 'Добавить сервер' }))
  const modrinth = screen.getByRole('checkbox', { name: /Modrinth/ })
  const curseforge = screen.getByRole('checkbox', { name: /CurseForge/ })
  expect(modrinth).not.toBeChecked()
  expect(curseforge).not.toBeChecked()
  fireEvent.click(curseforge)
  fireEvent.click(screen.getByRole('button', { name: 'Выбрать ZIP' }))
  const submit = screen.getByRole('button', { name: 'Импортировать' })
  await waitFor(() => expect(submit).toBeEnabled())
  fireEvent.click(submit)
  expect(invoke).toHaveBeenCalledWith('import_server', {
    payload: { source: '/tmp/server.zip', name: undefined, modrinth: false, curseforge: true },
  })
})
