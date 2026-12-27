to: frontend/src/pages/{{ snake_plural }}/Form.tsx
skip_exists: true
message: "Frontend `Form` of the `{{ pascal_singular }}` pages was added successfully."
---
import { useState } from "react";
import type { ApiClientError } from "../../api/client";
import type { Create{{ pascal_singular }} } from "../../api/{{ snake_plural }}";
{%- for e in enums %}
import type { {{ e.enum_type }} } from "../../bindings/{{ e.enum_type }}";
{%- endfor %}
{% for e in enums %}
const {{ e.options_const }}: {{ e.enum_type }}[] = [{% for v in e.variants %}"{{ v.value }}"{% if not loop.last %}, {% endif %}{% endfor %}];
{% endfor %}
interface Props {
  /** The record to edit; none for a new one. */
  item?: Create{{ pascal_singular }};
  onSave: (data: Create{{ pascal_singular }}) => void;
  saving: boolean;
  error: ApiClientError | null;
}

/** The fields `New` and `Edit` share. */
export function Form({ item, onSave, saving, error }: Props) {
  const [form, setForm] = useState<Create{{ pascal_singular }}>({
{%- for f in fields %}
{%- if not f.owner %}
    {{ f.field_name }}: item{% if f.nullable %} ? item.{{ f.field_name }} : {% else %}?.{{ f.field_name }} ?? {% endif %}{{ f.initial_value }},
{%- endif %}
{%- endfor %}
  });
  // Messages the server attached to a field when it rejected the form.
  const fieldErrors = error?.errors ?? {};

  function set<K extends keyof Create{{ pascal_singular }}>(name: K, value: Create{{ pascal_singular }}[K]) {
    setForm((form) => ({ ...form, [name]: value }));
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSave(form);
      }}
    >
{%- for f in fields %}
{%- if not f.owner %}
      <div>
        <label htmlFor="{{ f.field_name }}">{{ f.label }}</label>{" "}
{%- if f.input_kind == "select" %}
        <select
          id="{{ f.field_name }}"
          value={form.{{ f.field_name }}{% if f.nullable %} ?? ""{% endif %}}
          onChange={(event) =>
            set("{{ f.field_name }}", {% if f.nullable %}(event.target.value || null) as {{ f.enum_type }} | null{% else %}event.target.value as {{ f.enum_type }}{% endif %})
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
          checked={form.{{ f.field_name }}{% if f.nullable %} ?? false{% endif %}}
          onChange={(event) => set("{{ f.field_name }}", event.target.checked)}
        />
{%- elif f.json_text %}
        <textarea
          id="{{ f.field_name }}"
          defaultValue={% raw %}{{% endraw %}{% if f.nullable %}form.{{ f.field_name }} == null ? "" : {% endif %}JSON.stringify(form.{{ f.field_name }})}
          onChange={({ target }) => {
            try {
              set("{{ f.field_name }}", {% if f.nullable %}target.value === "" ? null : {% endif %}JSON.parse(target.value));
              target.setCustomValidity("");
            } catch {
              target.setCustomValidity("Enter valid JSON.");
            }
          {% raw %}}}{% endraw %}
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- elif f.input_kind == "textarea" %}
        <textarea
          id="{{ f.field_name }}"
          value={form.{{ f.field_name }}{% if f.nullable %} ?? ""{% endif %}}
          onChange={(event) => set("{{ f.field_name }}", event.target.value{% if f.nullable %} || null{% endif %})}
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
          value={form.{{ f.field_name }}{% if f.nullable %} ?? ""{% endif %}}
          onChange={(event) =>
            set("{{ f.field_name }}", {% if f.nullable %}event.target.value === "" ? null : {% endif %}Number(event.target.value))
          }
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- elif f.input_kind == "datetime" and ("Timestamp" in f.rust_type or "DateTime" in f.rust_type) %}
        <input
          id="{{ f.field_name }}"
          type="datetime-local"
          value={form.{{ f.field_name }}{% if f.nullable %}?{% endif %}.slice(0, 16){% if f.nullable %} ?? ""{% endif %}}
          onChange={(event) =>
            set("{{ f.field_name }}", event.target.value ? `${event.target.value}:00{% if "Timestamp" in f.rust_type %}Z{% endif %}` : {% if f.nullable %}null{% else %}""{% endif %})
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
          value={form.{{ f.field_name }}{% if f.nullable %} ?? ""{% endif %}}
          onChange={(event) => set("{{ f.field_name }}", event.target.value{% if f.nullable %} || null{% endif %})}
{%- if not f.nullable %}
          required
{%- endif %}
        />
{%- endif %}
        {fieldErrors.{{ f.field_name }}?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
{%- endif %}
{%- endfor %}
      <button type="submit" disabled={saving}>
        {saving ? "Saving…" : item ? "Save" : "Create"}
      </button>
      {error && <p role="alert">{error.message}</p>}
    </form>
  );
}
