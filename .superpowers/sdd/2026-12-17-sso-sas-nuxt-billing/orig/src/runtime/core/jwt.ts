import { createRemoteJWKSet, customFetch, decodeProtectedHeader, errors, jwtVerify, type JWTPayload } from 'jose';

import type { SsoConfig } from './config';
import { SsoError } from './types';

/** Clocks differ by a little. More than this and a token is refused. */
const SKEW = 60;
/** The platform signs again when it retries, so a token this old was not sent just now. */
const MAX_AGE = 15 * 60;

export interface VerifierOptions {
    config: SsoConfig;
    fetch: typeof fetch;
    timeoutMs: number;
    now: () => number;
    logger: Pick<Console, 'warn'>;
}

/**
 * The claims of a token the platform signed for this application, or `null` when it did not. Throws
 * a 503 when the platform's keys cannot be fetched, so the platform sends the message again.
 */
export function tokenVerifier({ config, fetch, timeoutMs, now, logger }: VerifierOptions) {
    // Kept five minutes at most, so a withdrawn key stops being trusted quickly, and fetched again
    // for an unknown `kid`, at most every ten seconds.
    const keys = createRemoteJWKSet(new URL(`${config.url}/.well-known/jwks.json`), {
        cacheMaxAge: 5 * 60 * 1000,
        cooldownDuration: 10 * 1000,
        timeoutDuration: timeoutMs,
        [customFetch]: fetch,
    });
    const refuse = (why: string) => {
        logger.warn(`sso-sas: refused a token from the SSO platform: ${why}`);

        return null;
    };

    return async (token: string): Promise<JWTPayload | null> => {
        let claims: JWTPayload;
        try {
            if (!decodeProtectedHeader(token).kid) {
                return refuse('it names no key');
            }
            claims = (
                await jwtVerify(
                    token,
                    async (header, input) => {
                        try {
                            return await keys(header, input);
                        } catch (error) {
                            if (error instanceof errors.JWKSNoMatchingKey) throw error;
                            throw new SsoError(503, "The sign-in platform's keys could not be fetched.");
                        }
                    },
                    // Never let the token name its own algorithm: `none` and shared-secret ones are
                    // the classic forgeries.
                    { algorithms: ['RS256'], clockTolerance: SKEW, currentDate: new Date(now()) },
                )
            ).payload;
        } catch (error) {
            if (error instanceof SsoError) throw error;

            return refuse((error as Error).message);
        }

        const seconds = Math.floor(now() / 1000);
        const audiences = [claims.aud].flat();
        if (claims.iss?.replace(/\/+$/, '') !== config.url) return refuse('it is from another issuer');
        if (!audiences.includes(config.clientId)) return refuse('it is for another application');
        if (typeof claims.iat !== 'number' || claims.iat > seconds + SKEW || claims.iat < seconds - MAX_AGE) {
            return refuse('it was not issued just now');
        }

        return claims;
    };
}
