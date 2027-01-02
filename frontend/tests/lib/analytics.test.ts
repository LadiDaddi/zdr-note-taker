import { afterAll, expect, mock, test } from 'bun:test';
const originalCore = { ...await import('@tauri-apps/api/core') };
afterAll(() => { mock.module('@tauri-apps/api/core', () => originalCore); });

const invokeMock = mock(async () => null);
mock.module('@tauri-apps/api/core', () => ({ ...originalCore, invoke: invokeMock }));
const { Analytics } = await import('../../src/lib/analytics');

test('telemetry methods never reach native code or the network', async () => {
  const originalFetch = globalThis.fetch;
  const fetchMock = mock(async () => new Response());
  globalThis.fetch = fetchMock as unknown as typeof fetch;
  try {
    const methods = Object.getOwnPropertyNames(Analytics)
      .filter((name) => typeof (Analytics as any)[name] === 'function');
    expect(methods.length).toBeGreaterThan(30);
    for (const name of methods) await (Analytics as any)[name]('a', 'b', 'c', 'd');
  } finally {
    globalThis.fetch = originalFetch;
  }
  expect(invokeMock).not.toHaveBeenCalled();
  expect(fetchMock).not.toHaveBeenCalled();
});
