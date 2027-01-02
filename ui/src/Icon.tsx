const paths = {
  edit: 'M4 20l4-1 12-12-3-3L5 16l-1 4zM15 6l3 3',
  forward: 'M9 18l6-6-6-6',
  file: 'M6 3h8l4 4v14H6zM14 3v5h4',
  folder: 'M3 19V5h7l2 3h9v11Z',
  coffee: 'M4 10h13v4a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5ZM17 11h2a3 3 0 0 1-2 6M8 3v3m5-3v3',
  terminal: 'M4 5l7 7-7 7M12 19h8',
  zip: 'M5 3h9l5 5v13H5ZM10 3v3h2v3h-2v3h2v4h-2v-4',
  close: 'M6 6l12 12M18 6L6 18',
  photo: 'M3 4h18v16H3ZM3 17l6-6 4 4 5-5 3 3M15 8h1',
  back: 'M15 18l-6-6 6-6',
  plus: 'M4 12h16M12 4v16',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
  grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  list: 'M4 5h16M4 12h16M4 19h16',
  sort: 'M3 5h11M3 10h8M3 15h5M18 5v15m-4-4 4 4 4-4',
  star: 'M12 2l3 6.5 7 1-5 5 1 7-6-3.5-6 3.5 1-7-5-5 7-1z',
  players: 'M13 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M2 21v-2a7 5 0 0 1 14 0v2M17 5q6 4 0 7m1 3q4 1 4 6',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
  trash: 'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 10v7m4-7v7',
  export: 'M12 16V3m-5 5 5-5 5 5M4 14v6h16v-6',
  play: 'M7 4v16l13-8z',
}

export function Icon({ name }: { name: keyof typeof paths }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
      strokeWidth={name === 'more' ? 3 : 1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  )
}
