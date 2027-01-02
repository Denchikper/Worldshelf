import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { PassportForm } from './PassportForm'

afterEach(cleanup)

test('сохраняет правки между разделами и показывает раздел с ошибкой', () => {
  const detail = {
    slug: 'snow', passport: { schema: 1, name: 'Зима' }, bytes: 42, favorite: false,
    notes: '', screenshots: [], files: [],
  }
  render(<PassportForm detail={detail} section="passport" onClose={vi.fn()} onSaved={vi.fn()} />)
  fireEvent.change(screen.getByLabelText('Название'), { target: { value: 'Снежный сезон' } })
  fireEvent.click(screen.getByRole('button', { name: /Игроки/ }))
  fireEvent.click(screen.getByRole('button', { name: 'Добавить игрока' }))
  fireEvent.change(screen.getByLabelText('Имя'), { target: { value: 'Mira' } })
  fireEvent.click(screen.getByRole('button', { name: 'Основное' }))
  expect(screen.getByLabelText('Название')).toHaveValue('Снежный сезон')
  fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }))
  expect(screen.getByRole('alert')).toHaveTextContent('UUID')
  expect(screen.getByLabelText('Имя')).toHaveValue('Mira')
})
