import type { Role, TenantStatus } from '@/components/console/types';

export interface AccountUser {
    name: string;
    email: string;
    public_id: string;
    email_verified_at: string | null;
    two_factor_confirmed_at: string | null;
    created_at: string;
}

export interface ConnectedApplication {
    name: string;
    code: string | null;
    url: string | null;
    lastUsedAt: string;
}

export interface Workspace {
    name: string;
    apps: { code: string; area: string; url: string | null }[];
}

export interface Organization {
    name: string;
    slug: string;
    role: Role;
    status: TenantStatus;
}

export interface SecurityEvent {
    id: number;
    action: string;
    ip: string | null;
    at: string;
}

export interface Passkey {
    id: number;
    name: string;
    last_used_at: string | null;
    created_at: string;
}
