export type RemoteEvent = {
  command: string;
  exitCode: number;
  durationMs: number;
  hostname: string;
  cwd: string;
  startedAt: string;
};

export type WhoAmI = {
  login: string;
  name: string | null;
  keyName: string | null;
  keyId: string;
};

// Neon can accept the insert and still be slow to return. A short abort
// reports a failure after the run is already stored.
const REQUEST_TIMEOUT_MS = 15_000;

export async function postRemoteEvent(
  apiUrl: string,
  apiKey: string,
  event: RemoteEvent,
): Promise<void> {
  const response = await request(`${apiUrl}/api/v1/events`, apiKey, {
    method: "POST",
    body: JSON.stringify(event),
  });
  if (!response.ok) {
    const detail = (await response.text()).slice(0, 200);
    throw new Error(
      detail
        ? `remote event rejected (${response.status}): ${detail}`
        : `remote event rejected (${response.status})`,
    );
  }
}

export async function fetchWhoami(apiUrl: string, apiKey: string): Promise<WhoAmI> {
  const response = await request(`${apiUrl}/api/v1/me`, apiKey, {
    method: "GET",
  });
  if (!response.ok) {
    throw new Error(`whoami failed (${response.status})`);
  }
  const body = (await response.json()) as Partial<WhoAmI>;
  if (typeof body.login !== "string" || typeof body.keyId !== "string") {
    throw new Error("whoami returned an unexpected payload");
  }
  return {
    login: body.login,
    name: typeof body.name === "string" ? body.name : null,
    keyName: typeof body.keyName === "string" ? body.keyName : null,
    keyId: body.keyId,
  };
}

function request(
  url: string,
  apiKey: string,
  init: { method: string; body?: string },
): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  return fetch(url, {
    method: init.method,
    headers: {
      authorization: `Bearer ${apiKey}`,
      accept: "application/json",
      ...(init.body ? { "content-type": "application/json" } : {}),
    },
    body: init.body,
    signal: controller.signal,
  }).finally(() => clearTimeout(timer));
}
