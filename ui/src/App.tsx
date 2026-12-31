import { useState } from 'react'
import { Library } from './Library'

export default function App() {
  const [slug, setSlug] = useState<string>()
  return <Library onSelect={setSlug} selectedSlug={slug} />
}
