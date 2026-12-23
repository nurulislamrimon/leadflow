import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { api } from "@/lib/api";

/**
 * Runs a write, then refreshes what is on screen. Records are joined into each
 * other's lists, and local reads are cheap, so everything visible is refetched.
 */
export function useAction<A, R>(run: (args: A) => Promise<R>, success?: string | ((result: R) => string | null)) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSuccess: async (result) => {
      const message = typeof success === "function" ? success(result) : success;
      if (message) toast.success(message);
      await client.invalidateQueries();
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useDebounced<T>(value: T, delay = 200): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

/** Binds Ctrl+key (Cmd+key on macOS). */
export function useShortcut(key: string, run: () => void) {
  useEffect(() => {
    const listener = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === key) {
        event.preventDefault();
        run();
      }
    };
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, [key, run]);
}

export const useSettings = () => useQuery({ queryKey: ["settings"], queryFn: api.settings });
export const useLookups = () => useQuery({ queryKey: ["lookups"], queryFn: api.lookups });
export const useStages = () => useQuery({ queryKey: ["stages"], queryFn: api.stages });
