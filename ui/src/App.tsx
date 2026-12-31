import { useState } from 'react'
import { Library } from './Library'
import { Server } from './Server'

export default function App() {
  const [slug, setSlug] = useState<string>()
  const [refresh, setRefresh] = useState(0)

  function refreshLibrary() {
    setRefresh((value) => value + 1)
  }

  return (
    <>
      <Library onSelect={setSlug} selectedSlug={slug} refresh={refresh} />
      {slug && <Server key={slug} slug={slug} onSaved={refreshLibrary} onBack={() => {
        setSlug(undefined)
        refreshLibrary()
      }} />}
    </>
  )
}
