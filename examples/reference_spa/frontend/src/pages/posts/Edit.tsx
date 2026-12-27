import { useNavigate, useParams } from "react-router";
import { usePost, useUpdatePost } from "../../api/posts";
import { Form } from "./Form";

export function Edit() {
  const navigate = useNavigate();
  const { id: idParam } = useParams<{ id: string }>();
  const id = Number(idParam);
  const isValidId = Number.isFinite(id) && id > 0;

  const { data, isLoading, isError, error } = usePost(isValidId ? id : NaN);
  const update = useUpdatePost();

  if (!isValidId) {
    return <p role="alert">Invalid post id.</p>;
  }

  if (isLoading) {
    return <p>Loading…</p>;
  }

  if (isError) {
    return <p role="alert">{error.message}</p>;
  }

  if (!data) {
    return <p>Post not found.</p>;
  }

  return (
    <div>
      <h1>Edit Post</h1>
      <Form
        // Start again from the record when it changed on the server.
        key={JSON.stringify(data)}
        item={data}
        saving={update.isPending}
        error={update.error}
        onSave={(data) =>
          update.mutate({ id, data }, { onSuccess: () => navigate(`/posts/${id}`) })
        }
      />
    </div>
  );
}
