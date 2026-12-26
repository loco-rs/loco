import { useState } from "react";
import type { FormEvent } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { ApiClientError, request } from "../api/client";

function resetError(err: unknown): string {
  if (!(err instanceof ApiClientError)) return "Failed to reset the password";
  if (err.status === 404) return "This reset link is invalid or has expired.";
  const messages = Object.entries(err.errors).map(
    ([field, list]) => `${field.replace(/_/g, " ")}: ${list?.join(", ")}`,
  );
  return messages.length > 0 ? messages.join("; ") : err.message;
}

export function ResetPassword() {
  const navigate = useNavigate();
  const { token = "" } = useParams();
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [isPending, setIsPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setError(null);
    setIsPending(true);
    try {
      await request<unknown>(
        "PATCH",
        `/api/passwords/${encodeURIComponent(token)}`,
        { password, password_confirmation: confirmation },
      );
      navigate("/login");
    } catch (err) {
      setError(resetError(err));
    } finally {
      setIsPending(false);
    }
  }

  return (
    <div>
      <h1>Reset password</h1>
      <form onSubmit={handleSubmit}>
        <div>
          <label htmlFor="password">New password</label>
          <input
            id="password"
            name="password"
            type="password"
            autoComplete="new-password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </div>
        <div>
          <label htmlFor="password_confirmation">Confirm new password</label>
          <input
            id="password_confirmation"
            name="password_confirmation"
            type="password"
            autoComplete="new-password"
            required
            value={confirmation}
            onChange={(e) => setConfirmation(e.target.value)}
          />
        </div>
        <button type="submit" disabled={isPending}>
          {isPending ? "Saving…" : "Reset password"}
        </button>
      </form>
      {error && <p role="alert">{error}</p>}
      <p>
        <Link to="/passwords/new">Request a new link</Link>
      </p>
    </div>
  );
}
