to: "frontend/src/pages/passwords/Edit.tsx"
skip_exists: true
---
{% raw %}import { Head, useForm, usePage } from '@inertiajs/react'
import type { FormEvent } from 'react'

interface Props {
  token: string
}

export default function Edit({ token }: Props) {
  const { errors } = usePage().props
  const form = useForm({ password: '', password_confirmation: '' })

  function submit(event: FormEvent) {
    event.preventDefault()
    form.patch(`/passwords/${token}`)
  }

  return (
    <main>
      <Head title="Update your password" />
      <h1>Update your password</h1>
      {errors.base && <p role="alert">{errors.base}</p>}
      <form onSubmit={submit}>
        <p>
          <label>
            New password{' '}
            <input
              type="password"
              autoComplete="new-password"
              required
              maxLength={1024}
              value={form.data.password}
              onChange={(event) => form.setData('password', event.target.value)}
            />
          </label>
        </p>
        {form.errors.password && <p role="alert">{form.errors.password}</p>}
        <p>
          <label>
            Repeat new password{' '}
            <input
              type="password"
              autoComplete="new-password"
              required
              maxLength={1024}
              value={form.data.password_confirmation}
              onChange={(event) => form.setData('password_confirmation', event.target.value)}
            />
          </label>
        </p>
        {form.errors.password_confirmation && <p role="alert">{form.errors.password_confirmation}</p>}
        <button disabled={form.processing}>Save</button>
      </form>
    </main>
  )
}
{% endraw %}