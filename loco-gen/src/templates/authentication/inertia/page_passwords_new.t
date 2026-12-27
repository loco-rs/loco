to: "frontend/src/pages/passwords/New.tsx"
skip_exists: true
---
{% raw %}import { Head, useForm, usePage } from '@inertiajs/react'
import type { FormEvent } from 'react'

export default function New() {
  const { flash, props: { errors } } = usePage()
  const form = useForm({ email: '' })

  function submit(event: FormEvent) {
    event.preventDefault()
    form.post('/passwords')
  }

  return (
    <main>
      <Head title="Forgot your password?" />
      <h1>Forgot your password?</h1>
      {flash.alert && <p role="alert">{flash.alert}</p>}
      {errors.base && <p role="alert">{errors.base}</p>}
      <form onSubmit={submit}>
        <p>
          <label>
            Email{' '}
            <input
              type="email"
              autoComplete="username"
              required
              autoFocus
              value={form.data.email}
              onChange={(event) => form.setData('email', event.target.value)}
            />
          </label>
        </p>
        <button disabled={form.processing}>Email reset instructions</button>
      </form>
    </main>
  )
}
{% endraw %}