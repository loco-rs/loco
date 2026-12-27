to: "frontend/src/pages/sessions/New.tsx"
skip_exists: true
---
{% raw %}import { Head, Link, useForm, usePage } from '@inertiajs/react'
import type { FormEvent } from 'react'

interface Props {
  return_to: string | null
}

export default function New({ return_to }: Props) {
  const { flash, props: { errors } } = usePage()
  const form = useForm({ email: '', password: '', return_to })

  function submit(event: FormEvent) {
    event.preventDefault()
    form.post('/session', { onSuccess: () => form.reset('password') })
  }

  return (
    <main>
      <Head title="Sign in" />
      <h1>Sign in</h1>
      {flash.notice && <p role="status">{flash.notice}</p>}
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
        <p>
          <label>
            Password{' '}
            <input
              type="password"
              autoComplete="current-password"
              required
              maxLength={1024}
              value={form.data.password}
              onChange={(event) => form.setData('password', event.target.value)}
            />
          </label>
        </p>
        <button disabled={form.processing}>Sign in</button>
      </form>
      <p>
        <Link href="/passwords/new">Forgot password?</Link>
      </p>
    </main>
  )
}
{% endraw %}