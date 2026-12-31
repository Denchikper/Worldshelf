import type { Passport } from './api'

const units = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ']

export function formatSize(bytes: number) {
  const magnitude = bytes > 0 ? Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1) : 0
  return `${(bytes / 1024 ** magnitude).toLocaleString('ru', { maximumFractionDigits: 1 })} ${units[magnitude]}`
}

export function formatYears(years: Passport['years']) {
  if (!years) return ''
  return years.from === years.to ? String(years.from) : `${years.from}–${years.to}`
}

export function formatLoader(loader: Passport['loader']) {
  if (!loader) return ''
  const names: Record<string, string> = { neoforge: 'NeoForge' }
  const name = names[loader.kind] ?? loader.kind.replace(/^./, (letter) => letter.toUpperCase())
  return [name, loader.version].filter(Boolean).join(' ')
}

const plurals = new Intl.PluralRules('ru')

function countLabel(count: number, labels: [string, string, string]) {
  const plural = plurals.select(count)
  return `${count} ${labels[plural === 'one' ? 0 : plural === 'few' ? 1 : 2]}`
}

export const countMods = (count: number) => countLabel(count, ['мод', 'мода', 'модов'])
export const countPlugins = (count: number) => countLabel(count, ['плагин', 'плагина', 'плагинов'])
export const countPlayers = (count: number) => countLabel(count, ['игрок', 'игрока', 'игроков'])
export const countFiles = (count: number) => countLabel(count, ['файл', 'файла', 'файлов'])
