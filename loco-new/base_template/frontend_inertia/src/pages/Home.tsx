import { Head, Link, router, useForm, usePage } from '@inertiajs/react'
import type { FormEvent } from 'react'

// The props `controllers::greetings::index` renders this page with.
interface Props {
  server_time: string
}

export default function Home({ server_time }: Props) {
  const { flash } = usePage()
  const form = useForm({ name: '' })

  function submit(event: FormEvent) {
    event.preventDefault()
    form.post('/greetings', { onSuccess: () => form.reset() })
  }

  return (
    <main>
      <Head title="Home" />
      <nav>
        <ul>
          <li><Link href="/">Home</Link></li>
          {/* scaffold:nav */}
        </ul>
      </nav>
      <h1>Welcome to Loco</h1>
      {flash.notice && <p role="status">{flash.notice}</p>}
      <form onSubmit={submit}>
        <label>
          Your name{' '}
          <input
            value={form.data.name}
            onChange={(event) => form.setData('name', event.target.value)}
          />
        </label>{' '}
        <button disabled={form.processing}>Greet me</button>
        {form.errors.name && <p role="alert">{form.errors.name}</p>}
      </form>
      <p>
        Server time: <time>{server_time}</time>{' '}
        <button type="button" onClick={() => router.reload({ only: ['server_time'] })}>
          Refresh
        </button>
      </p>
    </main>
  )
}
