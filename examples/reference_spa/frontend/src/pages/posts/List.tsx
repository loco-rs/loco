import { Link } from "react-router";
import { useListPosts, useRemovePost } from "../../api/posts";

export function List() {
  const { data, isLoading, isError, error } = useListPosts();
  const removePost = useRemovePost();

  if (isLoading) {
    return <p>Loading…</p>;
  }

  if (isError) {
    return <p role="alert">{error.message}</p>;
  }

  return (
    <div>
      <h1>Posts</h1>
      <p>
        <Link to="/posts/new">New Post</Link>
      </p>
      <table>
        <thead>
          <tr>
            <th>Title</th>
            <th>Content</th>
            <th>Status</th>
            <th>Price</th>
            <th>Published at</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {data?.results.map((item) => (
            <tr key={item.id}>
              <td>
                <Link to={`/posts/${item.id}`}>{item.title}</Link>
              </td>
              <td>{item.content}</td>
              <td>{item.status}</td>
              <td>{item.price}</td>
              <td>{item.published_at}</td>
              <td>
                <Link to={`/posts/${item.id}/edit`}>Edit</Link>{" "}
                <button
                  type="button"
                  disabled={removePost.isPending}
                  onClick={() => removePost.mutate(item.id)}
                >
                  Delete
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {removePost.isError && <p role="alert">{removePost.error.message}</p>}
    </div>
  );
}
