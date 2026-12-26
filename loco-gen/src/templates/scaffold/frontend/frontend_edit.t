to: frontend/src/pages/{{ snake_plural }}/Edit.tsx
skip_exists: true
message: "Frontend `Edit` page for `{{ pascal_singular }}` was added successfully."
---
import { useNavigate, useParams } from "react-router";
import { use{{ pascal_singular }}, useUpdate{{ pascal_singular }} } from "../../api/{{ snake_plural }}";
import { Form } from "./Form";

export function Edit() {
  const navigate = useNavigate();
  const { id: idParam } = useParams<{ id: string }>();
  const id = Number(idParam);
  const isValidId = Number.isFinite(id) && id > 0;

  const { data, isLoading, isError, error } = use{{ pascal_singular }}(isValidId ? id : NaN);
  const update = useUpdate{{ pascal_singular }}();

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
      <h1>Edit {{ pascal_singular }}</h1>
      <Form
        // Start again from the record when it changed on the server.
        key={JSON.stringify(data)}
        item={data}
        saving={update.isPending}
        error={update.error}
        onSave={(data) =>
          update.mutate({ id, data }, { onSuccess: () => navigate(`/{{ snake_plural }}/${id}`) })
        }
      />
    </div>
  );
}
