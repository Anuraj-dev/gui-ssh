// The Viewer's auth token: arrives once in the URL fragment (`#token=<t>`, never sent to a
// server), is kept in sessionStorage for this tab, and rides on the /ws URL as `?token=`.

const KEY = "gui-ssh-token";

export const NOT_AUTHORIZED =
  "Not authorized: open this Viewer with `gui-ssh connect <host>`, or append " +
  "#token=<output of `gui-ssh token` on the Target>";

/** The token in a location hash such as `#token=abc`, if any. */
export function tokenFromHash(hash: string): string | undefined {
  const token = new URLSearchParams(hash.replace(/^#/, "")).get("token");
  return token === null || token === "" ? undefined : token;
}

interface Env {
  location: Pick<Location, "hash" | "pathname" | "search">;
  storage: Pick<Storage, "getItem" | "setItem">;
  history: Pick<History, "replaceState">;
}

/**
 * Takes a token from the fragment into storage and strips the fragment, so it neither lingers in
 * the address bar nor survives into bookmarks. Falls back to the stored token (e.g. after reload).
 */
export function loadToken(env: Env): string | undefined {
  const fromHash = tokenFromHash(env.location.hash);
  if (fromHash !== undefined) {
    try {
      env.storage.setItem(KEY, fromHash);
    } catch {
      // Storage can be blocked; the token still works for this page load.
    }
    env.history.replaceState(null, "", env.location.pathname + env.location.search);
    return fromHash;
  }
  try {
    return env.storage.getItem(KEY) ?? undefined;
  } catch {
    return undefined;
  }
}

export function wsUrl(host: string, token: string): string {
  return `ws://${host}/ws?token=${encodeURIComponent(token)}`;
}

/** True when the daemon answers /ws with 401. A browser never exposes the status of a failed
 * WebSocket handshake, so this asks over plain HTTP: the token check runs before the upgrade. */
export async function isRejected(url: string): Promise<boolean> {
  try {
    return (await fetch(url.replace(/^ws:/, "http:"))).status === 401;
  } catch {
    return false;
  }
}
