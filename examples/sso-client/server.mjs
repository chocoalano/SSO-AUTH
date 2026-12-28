// A minimal application that signs users in through ESAS. It needs only Node, with no packages.
// A real one should use an OpenID Connect library; this shows what that library has to check.
import { createHash, createPublicKey, randomBytes, verify } from 'node:crypto';
import { createServer } from 'node:http';

const {
    ESAS_URL = 'http://localhost:8000',
    CLIENT_ID,
    CLIENT_SECRET,
    PORT = '4001',
    APP_NAME = 'Aplikasi A',
} = process.env;

if (!CLIENT_ID || !CLIENT_SECRET) {
    console.error('Set CLIENT_ID and CLIENT_SECRET. See docs/sso-integration.md.');
    process.exit(1);
}

const self = `http://localhost:${PORT}`;
// Cookies on localhost are shared by every port, so each application needs its own name.
const cookieName = `sso_example_${PORT}`;
const sessions = new Map();
const random = () => randomBytes(32).toString('base64url');
const escape = (value) => String(value).replace(/[&<>"']/g, (character) => `&#${character.charCodeAt(0)};`);

// Allowed difference between this server's clock and ESAS's, in seconds.
const CLOCK_TOLERANCE = 60;
// How long a fetched key is trusted, so a leaked one that ESAS withdraws stops working here too.
const KEYS_MAX_AGE = 5 * 60 * 1000;
let keys = { fetched: 0, list: [] };
const seen = new Set();
const blocked = new Set();

async function publicKey(kid) {
    const known = () => keys.list.find((key) => key.kid === kid);

    if (!known() || Date.now() - keys.fetched > KEYS_MAX_AGE) {
        const response = await fetch(`${ESAS_URL}/.well-known/jwks.json`);
        keys = { fetched: Date.now(), list: (await response.json()).keys };
    }

    return known() && createPublicKey({ key: known(), format: 'jwk' });
}

// The claims of a JWT of the expected kind that ESAS signed for this application, or an error.
async function claimsOf(token, kind) {
    const [header, payload, signature] = String(token).split('.');
    const read = (part) => JSON.parse(Buffer.from(part, 'base64url').toString());
    const { alg, typ, kid } = read(header);
    const key = alg === 'RS256' && typ === kind && (await publicKey(kid));

    if (!key || !verify('RSA-SHA256', Buffer.from(`${header}.${payload}`), key, Buffer.from(signature, 'base64url'))) {
        throw new Error('tanda tangan tidak sah');
    }

    const claims = read(payload);
    const now = Date.now() / 1000;
    if (claims.iss !== ESAS_URL || claims.aud !== CLIENT_ID) throw new Error('iss atau aud salah');
    if (claims.exp !== undefined && claims.exp < now - CLOCK_TOLERANCE) throw new Error('sudah kedaluwarsa');
    if (claims.iat > now + CLOCK_TOLERANCE) throw new Error('terbit di masa depan');

    return claims;
}

function endSessionsOf(sub) {
    for (const [id, session] of sessions) {
        if (session.sub === sub) sessions.delete(id);
    }
}

// What ESAS posts on its own: a logout token as a form, or a security event token as the body.
async function receive(path, body) {
    const isLogout = path === '/backchannel-logout';
    const token = isLogout ? new URLSearchParams(body).get('logout_token') : body;
    const claims = await claimsOf(token, isLogout ? 'logout+jwt' : 'secevent+jwt');

    if (seen.has(claims.jti)) return;
    const [[event, details]] = Object.entries(claims.events);
    const name = event.split(/[:/]/).at(-1);
    console.log(`${APP_NAME} diberi tahu: ${name} ${JSON.stringify(details)}`);

    if (name === 'account-suspended') blocked.add(claims.sub);
    if (name === 'account-restored') blocked.delete(claims.sub);
    // A real application also removes personal data on `account-deleted`, and narrows what the
    // person sees to `details.tenants` on `access-changed`.
    const lostAccess = name === 'access-changed' && details.tenants.length === 0;
    if (isLogout || lostAccess || name === 'account-suspended' || name === 'account-deleted') {
        endSessionsOf(claims.sub);
    }
    seen.add(claims.jti);
}

async function requestTokens(parameters) {
    const response = await fetch(`${ESAS_URL}/api/oauth/token`, {
        method: 'POST',
        body: new URLSearchParams({ client_id: CLIENT_ID, client_secret: CLIENT_SECRET, ...parameters }),
    });

    return response.ok ? response.json() : null;
}

// A real application may cache this for up to 60 seconds. It is the safety net for a notice that
// never arrives.
async function currentUser(session) {
    if (!session.tokens) return null;

    const userinfo = () =>
        fetch(`${ESAS_URL}/api/oauth/userinfo`, {
            headers: { authorization: `Bearer ${session.tokens.access_token}` },
        });
    let response = await userinfo();

    if (response.status === 401) {
        session.tokens = await requestTokens({
            grant_type: 'refresh_token',
            refresh_token: session.tokens.refresh_token,
        });
        if (!session.tokens) return null;
        response = await userinfo();
    }

    return response.ok ? response.json() : null;
}

function page(response, body) {
    response.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    response.end(
        `<!doctype html><meta charset="utf-8"><title>${escape(APP_NAME)}</title>` +
            `<body style="font-family:system-ui;max-width:32rem;margin:4rem auto"><h1>${escape(APP_NAME)}</h1>${body}`,
    );
}

function redirect(response, location) {
    response.writeHead(302, { location });
    response.end();
}

createServer(async (request, response) => {
    const url = new URL(request.url, self);

    if (request.method === 'POST' && ['/backchannel-logout', '/events'].includes(url.pathname)) {
        let body = '';
        for await (const chunk of request) body += chunk;

        try {
            await receive(url.pathname, body);
            response.writeHead(200).end();
        } catch (error) {
            console.log(`${APP_NAME} menolak pemberitahuan: ${error.message}`);
            response.writeHead(400).end();
        }

        return;
    }

    const cookie = request.headers.cookie?.match(new RegExp(`(?:^|; )${cookieName}=([^;]+)`))?.[1];
    let id = cookie;
    let session = sessions.get(id);

    if (!session) {
        id = random();
        session = {};
        sessions.set(id, session);
        response.setHeader('set-cookie', `${cookieName}=${id}; Path=/; HttpOnly; SameSite=Lax`);
    }

    if (url.pathname === '/login') {
        session.state = random();
        session.verifier = random();
        session.nonce = random();

        const authorize = new URL(`${ESAS_URL}/oauth/authorize`);
        authorize.search = new URLSearchParams({
            response_type: 'code',
            client_id: CLIENT_ID,
            redirect_uri: `${self}/callback`,
            state: session.state,
            nonce: session.nonce,
            scope: 'openid profile email',
            code_challenge: createHash('sha256').update(session.verifier).digest('base64url'),
            code_challenge_method: 'S256',
        });

        return redirect(response, authorize.href);
    }

    if (url.pathname === '/callback') {
        const isOurs =
            session.state &&
            url.searchParams.get('state') === session.state &&
            url.searchParams.get('iss') === ESAS_URL;
        if (!isOurs || !url.searchParams.get('code')) {
            const reason =
                url.searchParams.get('error') === 'access_denied'
                    ? 'Tenant Anda belum mengaktifkan aplikasi ini.'
                    : 'Gagal masuk.';

            return page(response, `<p>${reason}</p><a href="/login">Coba lagi</a>`);
        }

        session.tokens = await requestTokens({
            grant_type: 'authorization_code',
            redirect_uri: `${self}/callback`,
            code: url.searchParams.get('code'),
            code_verifier: session.verifier,
        });
        try {
            const claims = await claimsOf(session.tokens?.id_token, 'JWT');
            if (claims.nonce !== session.nonce || blocked.has(claims.sub)) throw new Error('ditolak');
            session.sub = claims.sub;
        } catch (error) {
            delete session.tokens;
            console.log(`${APP_NAME} menolak ID token: ${error.message}`);
        }
        delete session.state;
        delete session.verifier;
        delete session.nonce;

        return redirect(response, '/');
    }

    if (url.pathname === '/logout') {
        const hint = session.tokens?.id_token;
        sessions.delete(id);

        const logout = new URL(`${ESAS_URL}/oauth/logout`);
        logout.search = new URLSearchParams({
            client_id: CLIENT_ID,
            post_logout_redirect_uri: `${self}/`,
            ...(hint && { id_token_hint: hint }),
        });

        return redirect(response, logout.href);
    }

    const user = await currentUser(session);

    if (!user) return page(response, '<p>Anda belum masuk.</p><a href="/login">Masuk dengan ESAS</a>');

    return page(
        response,
        `<p>Masuk sebagai <strong>${escape(user.name)}</strong> (${escape(user.email)})</p>` +
            `<p>sub: <code>${escape(user.sub)}</code></p>` +
            (user.tenants ? `<p>Tenant: ${user.tenants.map((tenant) => escape(tenant.name)).join(', ')}</p>` : '') +
            '<a href="/logout">Keluar</a>',
    );
}).listen(Number(PORT), 'localhost', () => console.log(`${APP_NAME} berjalan di ${self}`));
