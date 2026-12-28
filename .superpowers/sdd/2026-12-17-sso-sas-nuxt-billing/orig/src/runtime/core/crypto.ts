import { createCipheriv, createDecipheriv, createHash, hkdfSync, randomBytes } from 'node:crypto';

/** 256 random bits, safe in a cookie, a URL or a store key. */
export const randomId = (): string => randomBytes(32).toString('base64url');

export const isId = (value: unknown): value is string => typeof value === 'string' && /^[\w-]{43}$/.test(value);

export const digest = (value: string): string => createHash('sha256').update(value).digest('base64url');

export const challengeOf = digest;

const keyOf = (secret: string) => Buffer.from(hkdfSync('sha256', secret, 'sso-sas', 'tokens', 32));

export function seal(secret: string, text: string): string {
    const iv = randomBytes(12);
    const cipher = createCipheriv('aes-256-gcm', keyOf(secret), iv);
    const sealed = Buffer.concat([cipher.update(text, 'utf8'), cipher.final()]);

    return [iv, cipher.getAuthTag(), sealed].map((part) => part.toString('base64url')).join('.');
}

/** `null` when it was sealed with another secret, or changed since. */
export function open(secret: string, sealed: string): string | null {
    try {
        const [iv, tag, data] = sealed.split('.').map((part) => Buffer.from(part, 'base64url'));
        const decipher = createDecipheriv('aes-256-gcm', keyOf(secret), iv!, { authTagLength: 16 });
        decipher.setAuthTag(tag!);

        return Buffer.concat([decipher.update(data!), decipher.final()]).toString('utf8');
    } catch {
        return null;
    }
}
