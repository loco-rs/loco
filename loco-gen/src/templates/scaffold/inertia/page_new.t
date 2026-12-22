to: frontend/src/pages/{{ snake_plural }}/New.tsx
skip_exists: true
---
import { Head, Link } from '@inertiajs/react'
import Form from './Form'

export default function New() {
  return (
    <main>
      <Head title="New {{ pascal_singular }}" />
      <h1>New {{ pascal_singular }}</h1>
      <Form />
      <p>
        <Link href="/{{ snake_plural }}">Back to the list</Link>
      </p>
    </main>
  )
}
