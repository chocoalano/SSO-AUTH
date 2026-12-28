const SAFE_METHODS = ['GET', 'HEAD', 'OPTIONS'];

/** A path in this application that someone may be sent to after signing in, or `null`. */
export function safeReturnTo(value: unknown): string | null {
    // Browsers drop tabs and newlines, which would turn `/\t/host` into another site.
    if (typeof value !== 'string' || !value.startsWith('/') || /[\u0000-\u001f\u007f]/.test(value)) {
        return null;
    }

    return value[1] === '/' || value[1] === '\\' ? null : value;
}

/** Whether a request may change something with the person's cookie. */
export function isAllowedOrigin(
    method: string,
    headers: { origin?: string; secFetchSite?: string },
    appUrl: string,
): boolean {
    if (SAFE_METHODS.includes(method.toUpperCase()) || headers.secFetchSite === 'same-origin') {
        return true;
    }

    return headers.origin === new URL(appUrl).origin;
}
