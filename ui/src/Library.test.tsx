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

test('переименовывает сервер из контекстного меню полки', async () => {
  let name = 'Снег'
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    const entry = { slug: 'snow', passport: { name }, bytes: 42, favorite: false }
    if (command === 'list_servers') return { servers: [entry], warnings: [] }
    if (command === 'get_server') return { ...entry, notes: 'Заметка' }
    if (command === 'save_server') {
      const { edit } = (args as { payload: { edit: { name: string; notes: string } } }).payload
      expect(edit.notes).toBe('Заметка')
      name = edit.name
    }
  })
  render(<App />)
  fireEvent.contextMenu(await screen.findByRole('button', { name: 'Снег' }))
  fireEvent.click(screen.getByRole('button', { name: 'Переименовать' }))
  fireEvent.change(screen.getByLabelText('Название'), { target: { value: 'Снежный сезон' } })
  fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }))
  expect(await screen.findByRole('button', { name: 'Снежный сезон' })).toBeVisible()
})
