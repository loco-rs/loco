import { useState } from "react";
import type { ApiClientError } from "../../api/client";
import type { CreatePost } from "../../api/posts";
import type { PostStatus } from "../../bindings/PostStatus";

const STATUS_OPTIONS: PostStatus[] = ["draft", "published", "archived"];

interface Props {
  /** The record to edit; none for a new one. */
  item?: CreatePost;
  onSave: (data: CreatePost) => void;
  saving: boolean;
  error: ApiClientError | null;
}

/** The fields `New` and `Edit` share. */
export function Form({ item, onSave, saving, error }: Props) {
  const [form, setForm] = useState<CreatePost>({
    title: item?.title ?? "",
    content: item?.content ?? "",
    status: item?.status ?? "draft",
    price: item?.price ?? "",
    published_at: item ? item.published_at : null,
  });
  // Messages the server attached to a field when it rejected the form.
  const fieldErrors = error?.errors ?? {};

  function set<K extends keyof CreatePost>(name: K, value: CreatePost[K]) {
    setForm((form) => ({ ...form, [name]: value }));
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSave(form);
      }}
    >
      <div>
        <label htmlFor="title">Title</label>{" "}
        <input
          id="title"
          type="text"
          value={form.title}
          onChange={(event) => set("title", event.target.value)}
          required
        />
        {fieldErrors.title?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
      <div>
        <label htmlFor="content">Content</label>{" "}
        <textarea
          id="content"
          value={form.content}
          onChange={(event) => set("content", event.target.value)}
          required
        />
        {fieldErrors.content?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
      <div>
        <label htmlFor="status">Status</label>{" "}
        <select
          id="status"
          value={form.status}
          onChange={(event) =>
            set("status", event.target.value as PostStatus)
          }
        >
          {STATUS_OPTIONS.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
        {fieldErrors.status?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
      <div>
        <label htmlFor="price">Price</label>{" "}
        <input
          id="price"
          type="number"
          step="any"
          value={form.price}
          onChange={(event) => set("price", event.target.value)}
          required
        />
        {fieldErrors.price?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
      <div>
        <label htmlFor="published_at">Published at</label>{" "}
        <input
          id="published_at"
          type="datetime-local"
          value={form.published_at?.slice(0, 16) ?? ""}
          onChange={(event) =>
            set("published_at", event.target.value ? `${event.target.value}:00Z` : null)
          }
        />
        {fieldErrors.published_at?.map((message) => (
          <p key={message} role="alert">
            {message}
          </p>
        ))}
      </div>
      <button type="submit" disabled={saving}>
        {saving ? "Saving…" : item ? "Save" : "Create"}
      </button>
      {error && <p role="alert">{error.message}</p>}
    </form>
  );
}
