let leaving = false;

/** Fetch from Request. When the session has ended, go and sign in again. */
export async function appFetch(input: string, init?: RequestInit) {
  const response = await fetch(input, init);
  if (response.status === 401 && !leaving) {
    leaving = true;
    const here = location.pathname + location.search;
    location.assign("/auth/login?next=" + encodeURIComponent(here));
  }
  return response;
}

export type Person = { email: string; name: string };
/** Null when sign-in is off for local development. */
export async function whoami(): Promise<Person | null> {
  const response = await appFetch("/api/v1/me", {
    signal: AbortSignal.timeout(16000),
  });
  if (!response.ok) throw new Error("Account unavailable");
  return response.json();
}
