import snow from './covers/0.png'
import forest from './covers/1.png'
import desert from './covers/2.png'
import night from './covers/3.png'
import cherry from './covers/4.png'
import river from './covers/5.png'

const covers = [snow, forest, desert, night, cherry, river]

export function Cover({ slug }: { slug: string }) {
  const hash = [...slug].reduce((value, char) => (Math.imul(value, 31) + char.charCodeAt(0)) >>> 0, 0)
  return <img className="cover" src={covers[hash % covers.length]} alt="" />
}
