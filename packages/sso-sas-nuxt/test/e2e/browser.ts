import { fetch } from '@nuxt/test-utils/e2e';

/** Keeps cookies between requests, the way a browser does. */
export function browser(request: (path: string, init: RequestInit) => Promise<Response> = fetch) {
    const cookies = new Map<string, string>();
    const set: string[] = [];

    return {
        cookies,
        set,
        async send(path: string, init: RequestInit = {}) {
            const response = await request(path, {
                ...init,
                redirect: 'manual',
                headers: {
                    cookie: [...cookies].map(([name, value]) => `${name}=${value}`).join('; '),
                    ...(init.headers as Record<string, string>),
                },
            });
            for (const header of response.headers.getSetCookie()) {
                set.push(header);
                const [name, value] = header.split(';')[0]!.split('=') as [string, string];
                if (value) cookies.set(name, value);
                else cookies.delete(name);
            }

            return response;
        },
    };
}
