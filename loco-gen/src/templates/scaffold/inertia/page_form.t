to: frontend/src/pages/{{ snake_plural }}/Form.tsx
skip_exists: true
---
import { useForm, usePage } from '@inertiajs/react'
import type { FormEvent } from 'react'
{%- for e in enums %}
import type { {{ e.enum_type }} } from '../../bindings/{{ e.enum_type }}'
{%- endfor %}
import type { {{ pascal_singular }}View } from '../../bindings/{{ pascal_singular }}View'
{% for e in enums %}
const {{ e.options_const }}: {{ e.enum_type }}[] = [{% for v in e.variants %}'{{ v.value }}'{% if not loop.last %}, {% endif %}{% endfor %}]
{% endfor %}
// What `{{ pascal_singular }}Params` in `src/controllers/{{ snake_plural }}.rs` reads.
type Fields = Omit<{{ pascal_singular }}View, 'id'{% if with_tz %} | 'created_at' | 'updated_at'{% endif %}{% for f in fields %}{% if f.owner or f.is_json %} | '{{ f.field_name }}'{% endif %}{% endfor %}>{% if has_json %} & {
{%- for f in fields %}{% if f.is_json %}
  {{ f.field_name }}: any
{%- endif %}{% endfor %}
}{% endif %}

/** Creates a {{ pascal_singular }}, or updates the one it is given. */
export default function Form({ item }: { item?: {{ pascal_singular }}View }) {
  const form = useForm<Fields>({
{%- for f in fields %}
{%- if not f.owner %}
    {{ f.field_name }}: item{% if f.nullable %} ? item.{{ f.field_name }} : {% else %}?.{{ f.field_name }} ?? {% endif %}{{ f.initial_value | replace(from='"', to="'") }},
{%- endif %}
{%- endfor %}
  })

  // An error of the whole form, not of one field.
  const { errors } = usePage().props

  function submit(event: FormEvent) {
    event.preventDefault()
    if (item) {
      form.put(`/{{ snake_plural }}/${item.id}`)
    } else {
      form.post('/{{ snake_plural }}')
    }
  }

  return (
    <form onSubmit={submit}>
      {errors.base && <p role="alert">{errors.base}</p>}
{%- for f in fields %}
{%- if not f.owner %}
      <div>
        <label htmlFor="{{ f.field_name }}">{{ f.label }}</label>{' '}
{%- if f.input_kind == "select" %}
        <select
          id="{{ f.field_name }}"
          value={form.data.{{ f.field_name }}{% if f.nullable %} ?? ''{% endif %}}
          onChange={(event) =>
            form.setData('{{ f.field_name }}', {% if f.nullable %}(event.target.value || null) as {{ f.enum_type }} | null{% else %}event.target.value as {{ f.enum_type }}{% endif %})
          }
        >
{%- if f.nullable %}
          <option value="">—</option>
{%- endif %}
          {% raw %}{{% endraw %}{{ f.options_const }}.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
{%- elif f.input_kind == "checkbox" %}
        <input
          id="{{ f.field_name }}"
          type="checkbox"
          checked={form.data.{{ f.field_name }}{% if f.nullable %} ?? false{% endif %}}
          onChange={(event) => form.setData('{{ f.field_name }}', event.target.checked)}
        />
{%- elif f.json_text %}
        <textarea
          id="{{ f.field_name }}"
          defaultValue={% raw %}{{% endraw %}{% if f.nullable %}form.data.{{ f.field_name }} == null ? '' : {% endif %}JSON.stringify(form.data.{{ f.field_name }})}
          onChange={({ target }) => {
            try {
              form.setData('{{ f.field_name }}', {% if f.nullable %}target.value === '' ? null : {% endif %}JSON.parse(target.value))
              target.setCustomValidity('')
            } catch {
              target.setCustomValidity('Enter valid JSON.')
            }
          {% raw %}}}{% endraw %}
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- elif f.input_kind == "textarea" %}
        <textarea
          id="{{ f.field_name }}"
          value={form.data.{{ f.field_name }}{% if f.nullable %} ?? ''{% endif %}}
          onChange={(event) => form.setData('{{ f.field_name }}', event.target.value{% if f.nullable %} || null{% endif %})}
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- elif f.input_kind == "number" %}
        <input
          id="{{ f.field_name }}"
          type="number"
{%- if "f32" in f.rust_type or "f64" in f.rust_type %}
          step="any"
{%- endif %}
          value={form.data.{{ f.field_name }}{% if f.nullable %} ?? ''{% endif %}}
          onChange={(event) =>
            form.setData('{{ f.field_name }}', {% if f.nullable %}event.target.value === '' ? null : {% endif %}Number(event.target.value))
          }
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- elif f.input_kind == "datetime" and ("Timestamp" in f.rust_type or "DateTime" in f.rust_type) %}
        <input
          id="{{ f.field_name }}"
          type="datetime-local"
          value={form.data.{{ f.field_name }}{% if f.nullable %}?{% endif %}.slice(0, 16){% if f.nullable %} ?? ''{% endif %}}
          onChange={(event) =>
            form.setData('{{ f.field_name }}', event.target.value ? `${event.target.value}:00{% if "Timestamp" in f.rust_type %}Z{% endif %}` : {% if f.nullable %}null{% else %}''{% endif %})
          }
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- else %}
        <input
          id="{{ f.field_name }}"
          type="{% if f.input_kind == "date" %}date{% elif f.input_kind == "datetime" %}time{% elif f.input_kind == "text_number" %}number{% else %}text{% endif %}"
{%- if f.input_kind == "text_number" %}
          step="any"
{%- elif f.input_kind == "datetime" %}
          step="1"
{%- endif %}
          value={form.data.{{ f.field_name }}{% if f.nullable %} ?? ''{% endif %}}
          onChange={(event) => form.setData('{{ f.field_name }}', event.target.value{% if f.nullable %} || null{% endif %})}
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- endif %}
        {form.errors.{{ f.field_name }} && <p role="alert">{form.errors.{{ f.field_name }}}</p>}
      </div>
{%- endif %}
{%- endfor %}
      <button disabled={form.processing}>{item ? 'Save' : 'Create'}</button>
    </form>
  )
}
