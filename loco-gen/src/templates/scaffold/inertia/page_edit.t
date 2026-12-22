to: frontend/src/pages/{{ snake_plural }}/Edit.tsx
skip_exists: true
---
import { Head, Link } from '@inertiajs/react'
import type { {{ pascal_singular }}View } from '../../bindings/{{ pascal_singular }}View'
import Form from './Form'

export default function Edit({ item }: { item: {{ pascal_singular }}View }) {
  return (
    <main>
      <Head title="Edit {{ pascal_singular }}" />
      <h1>Edit {{ pascal_singular }}</h1>
      <Form item={item} />
      <p>
        <Link href={`/{{ snake_plural }}/${item.id}`}>Back</Link>
      </p>
    </main>
  )
}
