export type Role = 'owner' | 'admin' | 'member' | 'employee';
export type TenantStatus = 'requested' | 'provisioning' | 'active' | 'failed' | 'suspended';

export interface ConsoleShell {
    user: { name: string; email: string };
    tenant: {
        name: string;
        slug: string;
        role: Role;
        status: TenantStatus;
        step: string | null;
        error: string | null;
    } | null;
    tenants: { name: string; slug: string; role: Role; status: TenantStatus }[];
    canManage: boolean;
    billingDue: boolean;
    superadmin: boolean;
}

export const tenantStatusLabels: Record<TenantStatus, string> = {
    requested: 'Menunggu',
    provisioning: 'Disiapkan',
    active: 'Aktif',
    failed: 'Gagal disiapkan',
    suspended: 'Ditangguhkan',
};

export const roleLabels: Record<Role, string> = {
    owner: 'Pemilik',
    admin: 'Admin',
    member: 'Anggota',
    employee: 'Karyawan',
};

/** The roles with a place in the console. Employees only open applications. */
export const consoleRoles: Role[] = ['owner', 'admin', 'member'];
