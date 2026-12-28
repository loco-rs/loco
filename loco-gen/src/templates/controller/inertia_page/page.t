to: frontend/src/pages/{{ action.page }}.tsx
skip_exists: true
---
import { Head } from '@inertiajs/react'

export default function {{ action.component }}Page() {
  return (
    <main>
      <Head title="{{ action.title }}" />
      <h1>{{ action.controller }}#{{ action.name }}</h1>
      <p>Find me in frontend/src/pages/{{ action.page }}.tsx</p>
    </main>
  )
}
