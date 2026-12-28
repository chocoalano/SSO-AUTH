/** A tenant that lets the signed-in person open this application. */
export interface Tenant {
    /** Never changes. Keep each tenant's data apart by this. */
    id: string;
    slug: string | null;
    name: string | null;
    /** Their role in the platform: `owner`, `admin` or `member`. It grants nothing in your application. */
    role: string;
    /** Their level in your application: `user` or `admin`. */
    appRole: string | null;
    /** `<code>.access`, and `<code>.manage` for an `admin`. */
    permissions: string[];
}

/** Who the platform says someone is. */
export interface Identity {
    /** Never changes, unlike the email address. Link accounts by it. */
    sub: string;
    name: string | null;
    email: string | null;
    emailVerified: boolean;
    /** Whether the account signs in with a second step. `false` when the platform does not say. */
    twoFactor: boolean;
    tenants: Tenant[];
}

/** What your application does for the platform's sign-in. */
export interface SsoAccount {
    /** Find the account by `identity.sub`, create it if there is none, and bring it up to date. */
    sync(identity: Identity): Promise<{ userId: string }>;
    /** The platform suspended or restored the account. May be called more than once. */
    suspended?(sub: string, suspended: boolean): Promise<void>;
    /** The platform deleted the account. May be called more than once. */
    deleted?(sub: string): Promise<void>;
}

export interface Session {
    sub: string;
    userId: string;
    name: string | null;
    email: string | null;
    emailVerified: boolean;
    twoFactor: boolean;
    tenants: Tenant[];
    /** Seconds since the epoch. */
    signedInAt: number;
}

/** What the pages may know about the person signed in. No tokens. */
export interface SessionResponse {
    loggedIn: boolean;
    user: { sub: string; userId: string; name: string | null; email: string | null } | null;
    tenants: Tenant[];
}

export interface SsoContext extends Session {
    tenant(id: string): Tenant | undefined;
    /** Whether the person may open this application in the tenant. */
    isMember(id: string): boolean;
    /** Whether the person administers this application in the tenant. */
    isAdmin(id: string): boolean;
    can(id: string, permission: string): boolean;
}

export function contextOf(session: Session): SsoContext {
    const tenant = (id: string) => session.tenants.find((candidate) => candidate.id === id);

    return {
        ...session,
        tenant,
        isMember: (id) => tenant(id) !== undefined,
        isAdmin: (id) => tenant(id)?.appRole === 'admin',
        can: (id, permission) => tenant(id)?.permissions.includes(permission) ?? false,
    };
}

export class SsoError extends Error {
    constructor(
        public status: number,
        message: string,
        /** The platform's name for the refusal, such as `actor_not_allowed`. */
        public code: string | null = null,
        /** What it said about each field of a request it could not accept. */
        public fields: Record<string, string[]> | null = null,
    ) {
        super(message);
        this.name = 'SsoError';
    }
}
