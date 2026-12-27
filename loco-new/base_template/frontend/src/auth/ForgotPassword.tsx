import { useState } from "react";
import type { FormEvent } from "react";
import { Link } from "react-router";
import { ApiClientError, post } from "../api/client";

export function ForgotPassword() {
  const [email, setEmail] = useState("");
  const [isPending, setIsPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isDone, setIsDone] = useState(false);

  async function handleSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setError(null);
    setIsPending(true);
    try {
      await post<unknown>("/api/passwords", { email });
      setIsDone(true);
    } catch (err) {
      setError(
        err instanceof ApiClientError ? err.message : "Failed to send the link",
      );
    } finally {
      setIsPending(false);
    }
  }

  // The server does not say whether the address is known, so neither does this.
  if (isDone) {
    return (
      <div>
        <h1>Check your email</h1>
        <p>If that address has an account, a reset link is on its way.</p>
        <p>
          <Link to="/login">Back to log in</Link>
        </p>
      </div>
    );
  }

  return (
    <div>
      <h1>Forgot password</h1>
      <form onSubmit={handleSubmit}>
        <div>
          <label htmlFor="email">Email</label>
          <input
            id="email"
            name="email"
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(e) => setEmail(e.target.value)}
          />
        </div>
        <button type="submit" disabled={isPending}>
          {isPending ? "Sending…" : "Send reset link"}
        </button>
      </form>
      {error && <p role="alert">{error}</p>}
      <p>
        <Link to="/login">Back to log in</Link>
      </p>
    </div>
  );
}
