import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from "@tanstack/react-query";
import type { CreatePost } from "../bindings/CreatePost";
import type { Page } from "../bindings/Page";
import type { PostView } from "../bindings/PostView";
import type { UpdatePost } from "../bindings/UpdatePost";
import { ApiClientError, del, get, post, put } from "./client";

export interface ListPostsParams {
  page?: number;
  page_size?: number;
  status?: string;
}

export const postKeys = {
  all: ["posts"] as const,
  list: (params?: ListPostsParams) =>
    ["posts", "list", params ?? {}] as const,
  detail: (id: number) => ["posts", "detail", id] as const,
};

function buildQueryString(params?: ListPostsParams): string {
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
  if (params.status !== undefined) {
    search.set("status", params.status);
  }
  const qs = search.toString();
  return qs ? `?${qs}` : "";
}

export function useListPosts(
  params?: ListPostsParams,
): UseQueryResult<Page<PostView>, ApiClientError> {
  return useQuery({
    queryKey: postKeys.list(params),
    queryFn: () => get<Page<PostView>>(`/api/posts${buildQueryString(params)}`),
  });
}

export function usePost(id: number): UseQueryResult<PostView, ApiClientError> {
  return useQuery({
    queryKey: postKeys.detail(id),
    queryFn: () => get<PostView>(`/api/posts/${id}`),
    enabled: Number.isFinite(id) && id > 0,
  });
}

export function useCreatePost(): UseMutationResult<
  PostView,
  ApiClientError,
  CreatePost
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (data: CreatePost) => post<PostView>("/api/posts", data),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: postKeys.all });
    },
  });
}

export interface UpdatePostVariables {
  id: number;
  data: UpdatePost;
}

export function useUpdatePost(): UseMutationResult<
  PostView,
  ApiClientError,
  UpdatePostVariables
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, data }: UpdatePostVariables) =>
      put<PostView>(`/api/posts/${id}`, data),
    onSuccess: (_data, variables) => {
      void queryClient.invalidateQueries({ queryKey: postKeys.all });
      void queryClient.invalidateQueries({
        queryKey: postKeys.detail(variables.id),
      });
    },
  });
}

export function useRemovePost(): UseMutationResult<
  void,
  ApiClientError,
  number
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => del(`/api/posts/${id}`),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: postKeys.all });
    },
  });
}
