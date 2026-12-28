import { describe, expect, it } from 'vitest';

import { isAllowedOrigin, safeReturnTo } from '../src/runtime/core/origin';

describe('safeReturnTo', () => {
    it.each(['//evil.test', '/\\evil.test', 'https://evil.test', '/a\tb', '/a\nb', 'dashboard', '', 5, undefined])(
        'refuses %j',
        (value) => {
            expect(safeReturnTo(value)).toBeNull();
        },
    );

    it('keeps a path with a query', () => {
        expect(safeReturnTo('/a?b=1#c')).toBe('/a?b=1#c');
    });
});

describe('isAllowedOrigin', () => {
    it('allows safe methods from anywhere', () => {
        for (const method of ['GET', 'head', 'OPTIONS']) {
            expect(isAllowedOrigin(method, { origin: 'https://evil.test' }, 'https://x.test')).toBe(true);
        }
    });

    it('allows an unsafe method only from this application', () => {
        expect(isAllowedOrigin('POST', { secFetchSite: 'same-origin' }, 'https://x.test/app')).toBe(true);
        expect(isAllowedOrigin('POST', { origin: 'https://x.test' }, 'https://x.test/app')).toBe(true);
        expect(
            isAllowedOrigin('POST', { origin: 'https://other.x.test', secFetchSite: 'same-site' }, 'https://x.test'),
        ).toBe(false);
        expect(isAllowedOrigin('PATCH', { origin: 'null' }, 'https://x.test')).toBe(false);
        expect(isAllowedOrigin('DELETE', {}, 'https://x.test')).toBe(false);
    });
});
