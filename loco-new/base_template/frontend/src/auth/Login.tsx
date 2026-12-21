import { useState } from "react";
import type { FormEvent } from "react";
import { Link, useNavigate } from "react-router";
import { ApiClientError, post } from "../api/client";
import { setToken } from "./token";

interface LoginResponse {
  token: string;
  user: { id: number; email: string };
}

function loginError(err: unknown): string {
  if (!(err instanceof ApiClientError)) return "Failed to log in";
  if (err.status === 401) return "Try another email address or password.";
  if (err.status === 429) return "Too many attempts. Try again later.";
  return err.message;
}

export function Login() {
  const navigate = useNavigate();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [isPending, setIsPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setError(null);
    setIsPending(true);
    try {
      const res = await post<LoginResponse>("/api/session", {
        email,
        password,
      });
      setToken(res.token);
      navigate("/");
    } catch (err) {
      setError(loginError(err));
    } finally {
      setIsPending(false);
    }
  }

  return (
    <div>
      <h1>Log in</h1>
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
        <div>
          <label htmlFor="password">Password</label>
          <input
            id="password"
            name="password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </div>
        <button type="submit" disabled={isPending}>
          {isPending ? "Logging in…" : "Log in"}
        </button>
      </form>
      {error && <p role="alert">{error}</p>}
      <p>
        <Link to="/passwords/new">Forgot password?</Link>
      </p>
    </div>
  );
}
