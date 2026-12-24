to: frontend/src/pages/{{ snake_plural }}/Index.tsx
skip_exists: true
message: "Pages for `{{ pascal_singular }}` were added to `frontend/src/pages/{{ snake_plural }}/`. Run `cargo test` to write the types they import."
injections:
- into: frontend/src/pages/Home.tsx
  after: "scaffold:nav"
  content: "{{ inertia_nav_injection }}"
---
import { Head, Link, router, usePage } from '@inertiajs/react'
import type { Pager } from '../../pager'
import type { {{ pascal_singular }}View } from '../../bindings/{{ pascal_singular }}View'

interface Props {
  {{ snake_plural }}: Pager<{{ pascal_singular }}View>
}

export default function Index(props: Props) {
  const { flash } = usePage()
  const { results, pagination } = props.{{ snake_plural }}
  const { page, page_size, total_pages } = pagination

  return (
    <main>
      <Head title="{{ pascal_plural }}" />
      <h1>{{ pascal_plural }}</h1>
      {flash.notice && <p role="status">{flash.notice}</p>}
      <p>
        <Link href="/{{ snake_plural }}/new">New {{ pascal_singular }}</Link>
      </p>
      <table>
        <thead>
          <tr>
{%- for f in fields %}
            <th>{{ f.label }}</th>
{%- endfor %}
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {results.map((item) => (
            <tr key={item.id}>
{%- for f in fields %}
{%- if f.field_name == title_field_name %}
              <td>
                <Link href={`/{{ snake_plural }}/${item.id}`}>{% raw %}{{% endraw %}{% if f.json_text %}JSON.stringify(item.{{ f.field_name }}){% elif f.input_kind == "checkbox" %}String(item.{{ f.field_name }}){% else %}item.{{ f.field_name }}{% if f.nullable %} ?? '—'{% endif %}{% endif %}}</Link>
              </td>
{%- elif f.input_kind == "checkbox" %}
              <td>{% raw %}{{% endraw %}{% if f.nullable %}item.{{ f.field_name }} == null ? '—' : {% endif %}item.{{ f.field_name }} ? 'Yes' : 'No'}</td>
{%- elif f.json_text %}
              <td>{JSON.stringify(item.{{ f.field_name }})}</td>
{%- else %}
              <td>{item.{{ f.field_name }}}</td>
{%- endif %}
{%- endfor %}
              <td>
                <Link href={`/{{ snake_plural }}/${item.id}/edit`}>Edit</Link>{' '}
                <button type="button" onClick={() => router.delete(`/{{ snake_plural }}/${item.id}`)}>
                  Delete
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {total_pages > 1 && (
        <p>
          {page > 1 && <Link href={`?page=${page - 1}&page_size=${page_size}`}>Previous</Link>} Page{' '}
          {page} of {total_pages}{' '}
          {page < total_pages && (
            <Link href={`?page=${page + 1}&page_size=${page_size}`}>Next</Link>
          )}
        </p>
      )}
    </main>
  )
}
