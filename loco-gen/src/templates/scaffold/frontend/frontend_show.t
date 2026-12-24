to: frontend/src/pages/{{ snake_plural }}/Show.tsx
skip_exists: true
message: "Frontend `Show` page for `{{ pascal_singular }}` was added successfully."
---
import { Link, useParams } from "react-router";
import { use{{ pascal_singular }} } from "../../api/{{ snake_plural }}";

export function Show() {
  const { id: idParam } = useParams<{ id: string }>();
  const id = Number(idParam);
  const isValidId = Number.isFinite(id) && id > 0;

  const { data, isLoading, isError, error } = use{{ pascal_singular }}(isValidId ? id : NaN);

  if (!isValidId) {
    return <p role="alert">Invalid {{ snake_singular }} id.</p>;
  }

  if (isLoading) {
    return <p>Loading…</p>;
  }

  if (isError) {
    return <p role="alert">{error.message}</p>;
  }

  if (!data) {
    return <p>{{ pascal_singular }} not found.</p>;
  }

  return (
    <div>
      <h1>{% for f in fields %}{% if f.field_name == title_field_name %}{% raw %}{{% endraw %}{% if f.json_text %}JSON.stringify(data.{{ f.field_name }}){% elif f.input_kind == "checkbox" %}String(data.{{ f.field_name }}){% else %}data.{{ f.field_name }}{% if f.nullable %} ?? "—"{% endif %}{% endif %}}{% endif %}{% endfor %}</h1>
      <dl>
{%- for f in fields %}
{%- if f.field_name != title_field_name %}
        <dt>{{ f.label }}</dt>
{%- if f.input_kind == "checkbox" %}
        <dd>{{ "{" }}{% if f.nullable %}data.{{ f.field_name }} == null ? "—" : {% endif %}data.{{ f.field_name }} ? "Yes" : "No"}</dd>
{%- elif f.json_text %}
        <dd>{JSON.stringify(data.{{ f.field_name }})}</dd>
{%- else %}
        <dd>{data.{{ f.field_name }}{% if f.nullable %} ?? "—"{% endif %}}</dd>
{%- endif %}
{%- endif %}
{%- endfor %}
{%- if with_tz %}
        <dt>Created at</dt>
        <dd>{data.created_at}</dd>
        <dt>Updated at</dt>
        <dd>{data.updated_at}</dd>
{%- endif %}
      </dl>
      <p>
        <Link to={`/{{ snake_plural }}/${data.id}/edit`}>Edit</Link>{" "}
        <Link to="/{{ snake_plural }}">Back to list</Link>
      </p>
    </div>
  );
}
