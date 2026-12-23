/** One page of a list, as the server's `Pager` sends it. */
export type Pager<T> = {
  results: T[];
  pagination: { page: number; page_size: number; total_pages: number; total_items: number };
};
