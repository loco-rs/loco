to: frontend/src/api/{{ snake_plural }}.ts
skip_exists: true
message: "Frontend API hooks `{{ snake_plural }}.ts` were added successfully."
---
import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from "@tanstack/react-query";
import type { Page } from "../bindings/Page";
import type { {{ pascal_singular }}View } from "../bindings/{{ pascal_singular }}View";
import { ApiClientError, del, get, post, put } from "./client";

/** What a client sends: the view without the columns the server owns. */
export type Create{{ pascal_singular }} = Omit<{{ pascal_singular }}View, "id"{% if with_tz %} | "created_at" | "updated_at"{% endif %}{% for f in fields %}{% if f.owner %} | "{{ f.field_name }}"{% endif %}{% endfor %}>;
export type Update{{ pascal_singular }} = Create{{ pascal_singular }};

export interface List{{ pascal_plural }}Params {
  page?: number;
  page_size?: number;
}

export const {{ camel_singular }}Keys = {
  all: ["{{ snake_plural }}"] as const,
  list: (params?: List{{ pascal_plural }}Params) =>
    ["{{ snake_plural }}", "list", params ?? {}] as const,
  detail: (id: number) => ["{{ snake_plural }}", "detail", id] as const,
};

function buildQueryString(params?: List{{ pascal_plural }}Params): string {
  if (!params) {
    return "";
  }
  const search = new URLSearchParams();
  if (params.page !== undefined) {
    search.set("page", String(params.page));
  }
  if (params.page_size !== undefined) {
    search.set("page_size", String(params.page_size));
  }
  const qs = search.toString();
  return qs ? `?${qs}` : "";
}

export function useList{{ pascal_plural }}(
  params?: List{{ pascal_plural }}Params,
): UseQueryResult<Page<{{ pascal_singular }}View>, ApiClientError> {
  return useQuery({
    queryKey: {{ camel_singular }}Keys.list(params),
    queryFn: () => get<Page<{{ pascal_singular }}View>>(`/api/{{ snake_plural }}${buildQueryString(params)}`),
  });
}

export function use{{ pascal_singular }}(id: number): UseQueryResult<{{ pascal_singular }}View, ApiClientError> {
  return useQuery({
    queryKey: {{ camel_singular }}Keys.detail(id),
    queryFn: () => get<{{ pascal_singular }}View>(`/api/{{ snake_plural }}/${id}`),
    enabled: Number.isFinite(id) && id > 0,
  });
}

export function useCreate{{ pascal_singular }}(): UseMutationResult<
  {{ pascal_singular }}View,
  ApiClientError,
  Create{{ pascal_singular }}
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (data: Create{{ pascal_singular }}) => post<{{ pascal_singular }}View>("/api/{{ snake_plural }}", data),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: {{ camel_singular }}Keys.all });
    },
  });
}

export interface Update{{ pascal_singular }}Variables {
  id: number;
  data: Update{{ pascal_singular }};
}

export function useUpdate{{ pascal_singular }}(): UseMutationResult<
  {{ pascal_singular }}View,
  ApiClientError,
  Update{{ pascal_singular }}Variables
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, data }: Update{{ pascal_singular }}Variables) =>
      put<{{ pascal_singular }}View>(`/api/{{ snake_plural }}/${id}`, data),
    onSuccess: (_data, variables) => {
      void queryClient.invalidateQueries({ queryKey: {{ camel_singular }}Keys.all });
      void queryClient.invalidateQueries({
        queryKey: {{ camel_singular }}Keys.detail(variables.id),
      });
    },
  });
}

export function useRemove{{ pascal_singular }}(): UseMutationResult<
  void,
  ApiClientError,
  number
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => del(`/api/{{ snake_plural }}/${id}`),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: {{ camel_singular }}Keys.all });
    },
  });
}
