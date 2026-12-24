to: frontend/src/pages/{{ snake_plural }}/New.tsx
skip_exists: true
message: "Frontend `New` page for `{{ pascal_singular }}` was added successfully."
---
import { useNavigate } from "react-router";
import { useCreate{{ pascal_singular }} } from "../../api/{{ snake_plural }}";
import { Form } from "./Form";

export function New() {
  const navigate = useNavigate();
  const { mutate, isPending, error } = useCreate{{ pascal_singular }}();

  return (
    <div>
      <h1>New {{ pascal_singular }}</h1>
      <Form
        saving={isPending}
        error={error}
        onSave={(data) =>
          mutate(data, { onSuccess: (created) => navigate(`/{{ snake_plural }}/${created.id}`) })
        }
      />
    </div>
  );
}
