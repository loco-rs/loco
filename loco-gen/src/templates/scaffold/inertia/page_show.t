to: frontend/src/pages/{{ snake_plural }}/Show.tsx
skip_exists: true
---
import { Head, Link, usePage } from '@inertiajs/react'
import type { {{ pascal_singular }}View } from '../../bindings/{{ pascal_singular }}View'

export default function Show({ item }: { item: {{ pascal_singular }}View }) {
  const { flash } = usePage()

  return (
    <main>
      <Head title="{{ pascal_singular }}" />
      <h1>{{ pascal_singular }}</h1>
      {flash.notice && <p role="status">{flash.notice}</p>}
      <dl>
{%- for f in fields %}
        <dt>{{ f.label }}</dt>
{%- if f.input_kind == "checkbox" %}
        <dd>{% raw %}{{% endraw %}{% if f.nullable %}item.{{ f.field_name }} == null ? '—' : {% endif %}item.{{ f.field_name }} ? 'Yes' : 'No'}</dd>
{%- elif f.json_text %}
        <dd>{JSON.stringify(item.{{ f.field_name }})}</dd>
{%- else %}
        <dd>{item.{{ f.field_name }}{% if f.nullable %} ?? '—'{% endif %}}</dd>
{%- endif %}
{%- endfor %}
{%- if with_tz %}
        <dt>Created at</dt>
        <dd>{item.created_at}</dd>
        <dt>Updated at</dt>
        <dd>{item.updated_at}</dd>
{%- endif %}
      </dl>
      <p>
        <Link href={`/{{ snake_plural }}/${item.id}/edit`}>Edit</Link>{' '}
        <Link href="/{{ snake_plural }}">Back to the list</Link>
      </p>
    </main>
  )
}
