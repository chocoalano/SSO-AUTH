import { Building2, Grid2x2, Receipt, Server, Users } from 'lucide-react';

import { clock, shortDate } from './time';

export interface AuditEntry {
    id: number;
    actor: string | null;
    action: string;
    target: string | null;
    at: string;
}

export const categories = {
    member: { label: 'Anggota', icon: Users },
    application: { label: 'Aplikasi', icon: Grid2x2 },
    company: { label: 'Perusahaan', icon: Building2 },
    billing: { label: 'Tagihan', icon: Receipt },
    tenant: { label: 'Tenant', icon: Server },
};

export type Category = keyof typeof categories;

const actions: Record<string, [string, Category]> = {
    tenant_created: ['Membuat tenant', 'tenant'],
    tenant_suspended: ['Menangguhkan tenant', 'tenant'],
    tenant_resumed: ['Membuka kembali tenant', 'tenant'],
    provisioning_requested: ['Menjalankan ulang penyiapan', 'tenant'],
    invoice_created: ['Membuat tagihan', 'billing'],
    invoice_paid: ['Tagihan lunas', 'billing'],
    payment_reversed: ['Pembayaran dikembalikan', 'billing'],
    application_activated: ['Mengaktifkan aplikasi', 'application'],
    application_disabled: ['Menonaktifkan aplikasi', 'application'],
    company_created: ['Menambah perusahaan', 'company'],
    company_renamed: ['Mengubah nama perusahaan', 'company'],
    company_archived: ['Mengarsipkan perusahaan', 'company'],
    company_restored: ['Memulihkan perusahaan', 'company'],
    branch_created: ['Menambah cabang', 'company'],
    member_invited: ['Mengundang anggota', 'member'],
    invitation_accepted: ['Menerima undangan', 'member'],
    member_role_changed: ['Mengubah peran anggota', 'member'],
    member_suspended: ['Menangguhkan anggota', 'member'],
    member_restored: ['Memulihkan anggota', 'member'],
    member_removed: ['Mencabut anggota', 'member'],
    member_account_deleted: ['Anggota menghapus akunnya', 'member'],
    admin_tenant_suspended: ['Operator menangguhkan tenant', 'tenant'],
    admin_tenant_resumed: ['Operator mengaktifkan tenant', 'tenant'],
    admin_provisioning_retried: ['Operator mengulang penyiapan', 'tenant'],
    app_access_changed: ['Mengubah akses aplikasi', 'member'],
    app_access_management_enabled: ['Mengizinkan aplikasi mengelola akses', 'application'],
    app_access_management_disabled: ['Mencabut izin aplikasi mengelola akses', 'application'],
    app_access_granted_by_app: ['Memberi akses lewat aplikasi', 'member'],
    app_access_revoked_by_app: ['Mencabut akses lewat aplikasi', 'member'],
    app_access_withdrawn_by_operator: ['Operator mencabut akses dari aplikasi', 'member'],
};

export const describe = (entry: AuditEntry): [string, Category] => actions[entry.action] ?? [entry.action, 'tenant'];

export function ActivityList({ entries, withDate = false }: { entries: AuditEntry[]; withDate?: boolean }) {
    return (
        <ul className="divide-y">
            {entries.map((entry) => {
                const [label, category] = describe(entry);
                const { icon: Icon } = categories[category];

                return (
                    <li key={entry.id} className="flex items-start gap-3 py-3 first:pt-0 last:pb-0">
                        <span className="flex size-8 shrink-0 items-center justify-center rounded-full border bg-muted">
                            <Icon className="size-4" />
                        </span>
                        <span className="min-w-0 flex-1 text-sm">
                            <span className="block font-medium">
                                {label}
                                {entry.target && (
                                    <span className="block font-normal break-words text-muted-foreground sm:inline">
                                        <span className="hidden sm:inline"> · </span>
                                        {entry.target}
                                    </span>
                                )}
                            </span>
                            <span className="block text-muted-foreground">oleh {entry.actor ?? 'Sistem'}</span>
                        </span>
                        <time dateTime={entry.at} className="shrink-0 text-right text-xs text-muted-foreground">
                            {withDate && <span className="block">{shortDate(entry.at)}</span>}
                            {clock(entry.at)}
                        </time>
                    </li>
                );
            })}
        </ul>
    );
}
