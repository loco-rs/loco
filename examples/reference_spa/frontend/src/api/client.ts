import type { ApiError } from "../bindings/ApiError";
import { clearToken, getToken } from "../auth/token";

export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

/** Messages per field, as the server reports a failed validation. */
export type FieldErrors = Partial<Record<string, string[]>>;

export class ApiClientError extends Error {
  readonly status: number;
  readonly body: ApiError | null;
  /**
   * Validation messages keyed by field (`base` for the record as a whole).
   * Empty unless the server answered with a validation failure.
   */
  readonly errors: FieldErrors;

  constructor(
    status: number,
    body: ApiError | null,
    errors: FieldErrors = {},
    message?: string,
  ) {
    super(body?.message ?? message ?? `Request failed with status ${status}`);
    this.name = "ApiClientError";
    this.status = status;
    this.body = body;
    this.errors = errors;
  }
}

interface ParsedError {
  body: ApiError | null;
  errors: FieldErrors;
  message?: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Field errors from either shape the framework sends: plain messages
 * (`errors.validation_response: unprocessable_entity`, a `422`) or
 * `{ code, message }` objects (the 1.x default, a `400`).
 */
function parseFieldErrors(value: unknown): FieldErrors {
  const errors: FieldErrors = {};
  if (!isRecord(value)) {
    return errors;
  }
  for (const [field, entries] of Object.entries(value)) {
    if (!Array.isArray(entries)) {
      continue;
    }
    const messages: string[] = [];
    for (const entry of entries as unknown[]) {
      if (typeof entry === "string") {
        messages.push(entry);
      } else if (isRecord(entry)) {
        const text = entry["message"] ?? entry["code"];
        if (typeof text === "string") {
          messages.push(text);
        }
      }
    }
    if (messages.length > 0) {
      errors[field] = messages;
    }
  }
  return errors;
}

/**
 * Reads an error response. The framework's own errors are
 * `{ error, description, errors }`; handlers written against the starter's
 * `ApiError` send `{ code, message }`. Both are understood.
 */
async function parseErrorBody(res: Response): Promise<ParsedError> {
  try {
    const data: unknown = await res.json();
    if (!isRecord(data)) {
      return { body: null, errors: {} };
    }
    if ("code" in data && "message" in data) {
      return { body: data as unknown as ApiError, errors: {} };
    }
    const description = data["description"];
    const error = data["error"];
    let message: string | undefined;
    if (typeof description === "string") {
      message = description;
    } else if (typeof error === "string") {
      message = error;
    }
    return { body: null, errors: parseFieldErrors(data["errors"]), message };
  } catch {
    return { body: null, errors: {} };
  }
}

export async function request<T>(
  method: HttpMethod,
  path: string,
  body?: unknown,
): Promise<T> {
  const headers: Record<string, string> = {};
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  const token = getToken();
  if (token) {
    headers["Authorization"] = `Bearer ${token}`;
  }

  const res = await fetch(path, {
    method,
    headers,
    credentials: "same-origin",
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });

  if (res.ok) {
    return res.status === 204 ? (undefined as T) : ((await res.json()) as T);
  }

  const parsed = await parseErrorBody(res);

  // A 401 from signing in means wrong credentials, which the form shows.
  const isSignIn = method === "POST" && path === "/api/auth/login";
  if (res.status === 401 && !isSignIn) {
    clearToken();
    window.location.href = "/login";
  }

  throw new ApiClientError(
    res.status,
    parsed.body,
    parsed.errors,
    parsed.message,
  );
}

export function get<T>(path: string): Promise<T> {
  return request<T>("GET", path);
}

export function post<T>(path: string, body: unknown): Promise<T> {
  return request<T>("POST", path, body);
}

export function put<T>(path: string, body: unknown): Promise<T> {
  return request<T>("PUT", path, body);
}

export function del(path: string): Promise<void> {
  return request<void>("DELETE", path);
}
