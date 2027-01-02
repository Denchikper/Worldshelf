import '@testing-library/jest-dom/vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { Console } from './Console'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
afterEach(cleanup)

const props = {
  server: { slug: 'snow', passport: { schema: 1, name: 'Снежный сезон' }, bytes: 42, favorite: false },
  snapshot: {
    slug: 'snow', ready: true, running: true, error: null, uptime: 3671,
    lines: ['first', 'second'], totalLines: 2, tps: 19.5, players: 2, maxPlayers: 20,
    memory: null, cpu: 0, address: '127.0.0.1:25565',
  },
  onStop: vi.fn(), onMinimize: vi.fn(), stopping: false, error: '',
}

test('скрывает очищенные строки при сдвиге журнала и повторном открытии', () => {
  const { rerender } = render(<Console {...props} />)
  expect(screen.getByText('19,5')).toBeInTheDocument()
  expect(screen.getByText('01:01:11')).toBeInTheDocument()
  fireEvent.click(screen.getByRole('button', { name: 'Очистить' }))
  rerender(<Console {...props} minimized />)
  expect(screen.queryByRole('region', { name: 'Консоль сервера' })).toBeNull()
  rerender(<Console {...props} snapshot={{ ...props.snapshot, lines: ['second', 'third'], totalLines: 3, tps: null }} />)
  expect(screen.getByRole('log')).toHaveTextContent(/^third$/)
  expect(screen.getByText('TPS').nextElementSibling).toHaveTextContent('—')
})

test('отправляет команду, возвращает её стрелкой и сохраняет ввод при ошибке', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(undefined).mockRejectedValueOnce('Нет связи')
  render(<Console {...props} />)
  const input = screen.getByLabelText('Команда сервера')
  fireEvent.change(input, { target: { value: '/list' } })
  fireEvent.click(screen.getByRole('button', { name: 'Отправить' }))
  expect(invoke).toHaveBeenCalledWith('send_command', { command: 'list' })
  await waitFor(() => expect(input).toHaveValue(''))
  fireEvent.keyDown(input, { key: 'ArrowUp' })
  expect(input).toHaveValue('list')
  fireEvent.click(screen.getByRole('button', { name: 'Отправить' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Нет связи')
  expect(input).toHaveValue('list')
})

test('требует подтверждения перед принудительным завершением', () => {
  const confirm = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValueOnce(true)
  const onStop = vi.fn()
  render(<Console {...props} stopping onStop={onStop} />)
  const force = screen.getByRole('button', { name: 'Завершить принудительно' })
  fireEvent.click(force)
  expect(onStop).not.toHaveBeenCalled()
  fireEvent.click(force)
  expect(onStop).toHaveBeenCalledWith(true)
  confirm.mockRestore()
})

test('выделяет уровни журнала Vanilla и Forge', () => {
  render(<Console {...props} snapshot={{ ...props.snapshot, totalLines: 3, lines: [
    '[04:33:05] [LanServerPinger #1/WARN] [minecraft/LanServerPinger]: No route to host',
    '[04:33:06] [Server thread/ERROR]: Failed to save',
    '[04:33:07] [Server thread/INFO]: Chat mentions ERROR',
  ] }} />)
  expect(screen.getByText('WARN').parentElement).toHaveClass('warning')
  expect(screen.getByText('ERROR', { exact: true }).parentElement).toHaveClass('failure')
  expect(screen.getByText('INFO').parentElement).not.toHaveClass('failure')
})

test('скрывает строки TPS и онлайна по умолчанию', () => {
  render(<Console {...props} snapshot={{ ...props.snapshot, totalLines: 4, lines: [
    '[04:50:26] [Server thread/INFO] [minecraft/MinecraftServer]: Dim minecraft:overworld: Mean tick time: 0,275 ms. Mean TPS: 20,000',
    '[04:50:26] [Server thread/INFO] [minecraft/MinecraftServer]: Overall: Mean tick time: 0,000 ms. Mean TPS: 20,000',
    '[04:50:26] [Server thread/INFO]: There are 0 of a max of 20 players online:',
    '[04:50:26] [Server thread/INFO]: Done (2.080s)! For help, type "help"',
  ] }} />)
  expect(screen.getByRole('log')).not.toHaveTextContent('Mean TPS')
  expect(screen.getByRole('log')).not.toHaveTextContent('players online')
  expect(screen.getByRole('log')).toHaveTextContent('Done')
  fireEvent.click(screen.getByRole('button', { name: 'Строки статистики' }))
  expect(screen.getByRole('log')).toHaveTextContent('Mean TPS')
  expect(screen.getByRole('log')).toHaveTextContent('players online')
})
