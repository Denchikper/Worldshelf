import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { afterEach, expect, test, vi } from 'vitest'
import { Server } from './Server'
import { CoverDialog } from './CoverDialog'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }))

afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

const photo = 'data:image/png;base64,Zm9v'
const button = (name: string) => screen.getByRole('button', { name })

test('обновляет обложку страницы и сообщает библиотеке об изменении', async () => {
  const onSaved = vi.fn()
  vi.mocked(invoke).mockResolvedValueOnce({
    slug: 'snow', passport: { schema: 1, name: 'Зима' }, cover: 'forest',
    bytes: 42, favorite: false, notes: '', screenshots: [], files: [],
  }).mockResolvedValueOnce({ cover: 'lighthouse' })
  render(<Server slug="snow" onStarted={vi.fn()} onRestore={vi.fn()} onBack={vi.fn()} onSaved={onSaved} />)
  fireEvent.click(await screen.findByRole('button', { name: 'Сменить обложку' }))
  expect(button('Лесной дом')).toHaveAttribute('aria-pressed', 'true')
  fireEvent.click(button('Маяк'))
  const src = button('Маяк').querySelector('img')!.src
  fireEvent.click(button('Сохранить'))
  await waitFor(() => expect(onSaved).toHaveBeenCalledOnce())
  expect(invoke).toHaveBeenLastCalledWith('set_cover', { payload: { slug: 'snow', preset: 'lighthouse' } })
  expect(button('Сменить обложку').querySelector('img')!.src).toBe(src)
})

test('показывает фото до сохранения, при отмене не записывает его', async () => {
  vi.mocked(open).mockResolvedValue('/photos/world.jpg')
  vi.mocked(invoke).mockResolvedValue(photo)
  const onClose = vi.fn()
  render(<CoverDialog slug="snow" onSaved={vi.fn()} onClose={onClose} />)
  fireEvent.click(button('Своё фото'))
  await waitFor(() => expect(document.querySelector('.cover.photo')).toHaveAttribute('src', photo))
  fireEvent.click(button('Отмена'))
  expect(onClose).toHaveBeenCalledOnce()
  expect(invoke).toHaveBeenCalledExactlyOnceWith('preview_cover', { payload: { source: '/photos/world.jpg' } })
})

test('отправляет только путь к фото и позволяет повторить сохранение при ошибке', async () => {
  const onSaved = vi.fn()
  vi.mocked(open).mockResolvedValue('/photos/world.jpg')
  vi.mocked(invoke).mockResolvedValueOnce(photo).mockRejectedValueOnce('Ошибка записи').mockResolvedValueOnce({ cover: photo })
  render(<CoverDialog slug="snow" onSaved={onSaved} onClose={vi.fn()} />)
  fireEvent.click(button('Своё фото'))
  await waitFor(() => expect(button('Сохранить')).toBeEnabled())
  fireEvent.click(button('Сохранить'))
  expect(await screen.findByRole('alert')).toHaveTextContent('Ошибка записи')
  fireEvent.click(button('Сохранить'))
  await waitFor(() => expect(onSaved).toHaveBeenCalledWith(photo))
  expect(invoke).toHaveBeenLastCalledWith('set_cover', { payload: { slug: 'snow', source: '/photos/world.jpg' } })
})

test('сбрасывает пользовательское фото на автоматическую обложку', async () => {
  const onSaved = vi.fn()
  vi.mocked(invoke).mockResolvedValue({})
  render(<CoverDialog slug="snow" cover={photo} onSaved={onSaved} onClose={vi.fn()} />)
  fireEvent.click(button('Автоматически'))
  fireEvent.click(button('Сохранить'))
  await waitFor(() => expect(onSaved).toHaveBeenCalledWith(undefined))
  expect(invoke).toHaveBeenCalledExactlyOnceWith('set_cover', { payload: { slug: 'snow' } })
})
