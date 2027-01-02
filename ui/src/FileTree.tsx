import { useMemo } from 'react'
import type { Detail } from './api'
import { formatSize } from './format'
import { Icon } from './Icon'

type Folder = { folders: Map<string, Folder>; files: [string, number][] }

function folder(): Folder {
  return { folders: new Map(), files: [] }
}

function Branch({ node }: { node: Folder }) {
  const folders = [...node.folders].sort(([a], [b]) => a.localeCompare(b, 'ru', { numeric: true }))
  const files = [...node.files].sort(([a], [b]) => a.localeCompare(b, 'ru', { numeric: true }))
  return <ul className="file-tree">
    {folders.map(([name, child]) => <li key={name}>
      <details>
        <summary className="file-tree-row">
          <span className="file-tree-chevron"><Icon name="forward" /></span>
          <Icon name="folder" /><span className="file-tree-name">{name}</span>
        </summary>
        {child.folders.size || child.files.length ? <Branch node={child} /> :
            <p className="file-tree-empty muted">Папка пуста</p>}
      </details>
    </li>)}
    {files.map(([name, bytes]) => <li className="file-tree-row file-tree-file" key={name}>
      <Icon name="file" /><span className="file-tree-name">{name}</span><small className="muted">{formatSize(bytes)}</small>
    </li>)}
  </ul>
}

function ensureFolder(parent: Folder, name: string) {
  let child = parent.folders.get(name)
  if (!child) {
    child = folder()
    parent.folders.set(name, child)
  }
  return child
}

export function FileTree({ files, directories }: Pick<Detail, 'files' | 'directories'>) {
  const root = useMemo(() => {
    const root = folder()
    for (const path of directories ?? []) {
      path.split('/').reduce(ensureFolder, root)
    }
    for (const { path, bytes } of files) {
      const parts = path.replace(/^server\//, '').split('/')
      const name = parts.pop()!
      parts.reduce(ensureFolder, root).files.push([name, bytes])
    }
    return root
  }, [files, directories])
  return <Branch node={root} />
}
