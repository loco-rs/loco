import { useNavigate } from "react-router";
import { useCreatePost } from "../../api/posts";
import { Form } from "./Form";

export function New() {
  const navigate = useNavigate();
  const { mutate, isPending, error } = useCreatePost();

  return (
    <div>
      <h1>New Post</h1>
      <Form
        saving={isPending}
        error={error}
        onSave={(data) =>
          mutate(data, { onSuccess: (created) => navigate(`/posts/${created.id}`) })
        }
      />
    </div>
  );
}
