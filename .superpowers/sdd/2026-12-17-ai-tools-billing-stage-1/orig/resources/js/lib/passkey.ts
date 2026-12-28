import { useSyncExternalStore } from 'react';

/** The browser side of passkeys: turns the server's Base64 URL into bytes and back. */

function toBytes(value: string) {
    return Uint8Array.from(atob(value.replaceAll('-', '+').replaceAll('_', '/')), (char) => char.charCodeAt(0));
}

function toText(buffer: ArrayBuffer) {
    return btoa(String.fromCharCode(...new Uint8Array(buffer)))
        .replaceAll('+', '-')
        .replaceAll('/', '_')
        .replace(/=+$/, '');
}

const unsubscribe = () => {};

/** False during server rendering, so the first paint matches. */
export function usePasskeySupport() {
    return useSyncExternalStore(
        () => unsubscribe,
        () => typeof window.PublicKeyCredential === 'function',
        () => false,
    );
}

export function xsrfToken() {
    const cookie = document.cookie.split('; ').find((entry) => entry.startsWith('XSRF-TOKEN='));

    return cookie ? decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) : '';
}

interface CreationOptions extends Omit<
    PublicKeyCredentialCreationOptions,
    'challenge' | 'user' | 'excludeCredentials'
> {
    challenge: string;
    user: { id: string; name: string; displayName: string };
    excludeCredentials: { type: 'public-key'; id: string }[];
}

export async function createPasskey(options: CreationOptions) {
    const credential = (await navigator.credentials.create({
        publicKey: {
            ...options,
            challenge: toBytes(options.challenge),
            user: { ...options.user, id: toBytes(options.user.id) },
            excludeCredentials: options.excludeCredentials.map((known) => ({ ...known, id: toBytes(known.id) })),
        },
    })) as PublicKeyCredential;
    const response = credential.response as AuthenticatorAttestationResponse;

    return {
        client_data_json: toText(response.clientDataJSON),
        authenticator_data: toText(response.getAuthenticatorData()),
        public_key: toText(response.getPublicKey()!),
        algorithm: response.getPublicKeyAlgorithm(),
    };
}

interface RequestOptions extends Omit<PublicKeyCredentialRequestOptions, 'challenge'> {
    challenge: string;
}

export async function signWithPasskey(options: RequestOptions) {
    const credential = (await navigator.credentials.get({
        publicKey: { ...options, challenge: toBytes(options.challenge) },
    })) as PublicKeyCredential;
    const response = credential.response as AuthenticatorAssertionResponse;

    return {
        credential_id: credential.id,
        client_data_json: toText(response.clientDataJSON),
        authenticator_data: toText(response.authenticatorData),
        signature: toText(response.signature),
    };
}
