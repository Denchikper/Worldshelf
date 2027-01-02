import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

export type Side = 'client' | 'server' | 'both'
export type Mod = {
  file: string
  id?: string
  name?: string
  version?: string
  sha1: string
  sha512: string
  side?: Side
  modrinth?: { project: string; version: string }
}
export type Passport = {
  schema: number
  id?: string
  name: string
  minecraft?: string
  loader?: { kind: string; version?: string }
  java?: number
  years?: { from: number; to: number }
  players?: { uuid: string; name?: string }[]
  ending?: string
  mods?: Mod[]
  plugins?: Mod[]
  edited?: string[]
}
export type Entry = { slug: string; passport: Passport; bytes: number; favorite: boolean; cover?: string }
export type Detail = Entry & { notes: string; screenshots: string[]; directories?: string[]; working_copy?: boolean; files: { path: string; bytes: number }[] }
export type Edit = Pick<Passport, 'name' | 'minecraft' | 'loader' | 'java' | 'years' | 'players' | 'ending'> & {
  notes: string
}

export function listServers() {
  return invoke<{ servers: Entry[]; warnings: string[] }>('list_servers')
}

export function getServer(slug: string) {
  return invoke<Detail>('get_server', { payload: { slug } })
}

export function importServer(source: string, name: string, modrinth: boolean) {
  return invoke<{ slug: string; warnings: string[] }>('import_server', {
    payload: { source, name: name.trim() || undefined, modrinth },
  })
}

export function saveServer(slug: string, edit: Edit) {
  return invoke<Detail>('save_server', { payload: { slug, edit } })
}

export function setFavorite(slug: string, favorite: boolean) {
  return invoke<Entry>('set_favorite', { payload: { slug, favorite } })
}

export function addScreenshot(slug: string, source: string) {
  return invoke<string>('add_screenshot', { payload: { slug, source } })
}

export function readScreenshot(slug: string, name: string) {
  return invoke<string>('read_screenshot', { payload: { slug, name } })
}

export function chooseSource(directory: boolean) {
  return open({
    directory,
    multiple: false,
    title: directory ? 'Выберите папку сервера' : 'Выберите ZIP-архив сервера',
    filters: directory ? undefined : [{ name: 'ZIP', extensions: ['zip'] }],
  })
}

export function setCover(slug: string, choice: { preset?: string; source?: string }) {
  return invoke<Entry>('set_cover', { payload: { slug, ...choice } })
}

export function previewCover(source: string) {
  return invoke<string>('preview_cover', { payload: { source } })
}

export function chooseScreenshot(title = 'Выберите скриншот') {
  return open({
    multiple: false,
    title,
    filters: [{ name: 'PNG и JPEG', extensions: ['png', 'jpg', 'jpeg'] }],
  })
}

export function errorMessage(error: unknown, fallback: string) {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : fallback
}

export type LaunchInfo = { java: number; installed: boolean; launchers: string[]; directory: string }

export function inspectLaunch(slug: string) {
  return invoke<LaunchInfo>('inspect_launch', { payload: { slug } })
}

export function launchServer(slug: string, launcher: string, eula: boolean, download: boolean) {
  return invoke<void>('launch_server', { payload: { slug, launcher, eula, download } })
}

export type ServerSnapshot = {
  slug: string
  running: boolean
  ready: boolean
  error: string | null
  lines: string[]
  totalLines: number
  cpu: number | null
  memory: number | null
  uptime: number
  players: number | null
  maxPlayers: number | null
  tps: number | null
  address: string | null
}

export function serverSnapshot() {
  return invoke<ServerSnapshot | null>('server_snapshot')
}

export function sendCommand(command: string) {
  return invoke<void>('send_command', { command })
}

export function stopServer(force = false) {
  return force ? invoke<void>('stop_server', { force }) : invoke<void>('stop_server')
}

export function searchPlugins(catalog: 'hangar' | 'modrinth', name: string) {
  return invoke<{ name: string; url: string }[]>('search_plugins', { catalog, name })
}

export function readServerLog(slug: string) {
  return invoke<string>('read_server_log', { payload: { slug } })
}

export function deleteServer(slug: string) {
  return invoke<void>('delete_server', { payload: { slug } })
}

export function openWorkingFolder(slug: string) {
  return invoke<void>('open_working_folder', { payload: { slug } })
}
