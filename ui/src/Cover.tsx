import snow from './covers/0.png'
import forest from './covers/1.png'
import desert from './covers/2.png'
import night from './covers/3.png'
import cherry from './covers/4.png'
import river from './covers/5.png'
import lighthouse from './covers/lighthouse.svg'
import islands from './covers/islands.svg'
import cavern from './covers/cavern.svg'

export const presets = [
  { id: 'snow', label: 'Снежный сезон', src: snow },
  { id: 'forest', label: 'Лесной дом', src: forest },
  { id: 'desert', label: 'Красные пески', src: desert },
  { id: 'night', label: 'Ночной город', src: night },
  { id: 'cherry', label: 'Вишнёвый край', src: cherry },
  { id: 'river', label: 'У реки', src: river },
  { id: 'lighthouse', label: 'Маяк', src: lighthouse },
  { id: 'islands', label: 'Парящие острова', src: islands },
  { id: 'cavern', label: 'Лавовая пещера', src: cavern },
]

// Keep the original automatic artwork stable as the gallery grows.
function automaticCover(slug: string) {
  const hash = [...slug].reduce((value, char) => (Math.imul(value, 31) + char.charCodeAt(0)) >>> 0, 0)
  return presets[hash % 6].src
}

export function Cover({ slug, cover }: { slug: string; cover?: string }) {
  const photo = cover?.startsWith('data:image/png;base64,')
  const src = photo ? cover : presets.find(({ id }) => id === cover)?.src ?? automaticCover(slug)
  return <img className={photo ? 'cover photo' : 'cover'} src={src} alt="" />
}
