import type { LucideIcon } from 'lucide-react';
import {
    Building2,
    Grid2x2,
    KeyRound,
    LogIn,
    Network,
    ShieldAlert,
    ShieldCheck,
    UserCog,
    UserPlus,
    Wallet,
} from 'lucide-react';

export type Kind = 'admin' | 'account' | 'tenant' | 'application' | 'client' | 'system';

export const kinds: Record<Kind, { label: string; icon: LucideIcon }> = {
    admin: { label: 'Tindakan operator', icon: ShieldCheck },
    account: { label: 'Akun', icon: UserCog },
    tenant: { label: 'Tenant', icon: Building2 },
    application: { label: 'Aplikasi', icon: Grid2x2 },
    client: { label: 'Klien SSO', icon: Network },
    system: { label: 'Sistem', icon: KeyRound },
};

/** How each recorded action reads, and what kind of thing it touched. */
const actions: Record<string, [string, Kind, LucideIcon?]> = {
    admin_user_suspended: ['Menangguhkan akun', 'admin'],
    admin_user_restored: ['Mengaktifkan akun', 'admin'],
    admin_user_secured: ['Mengamankan akun', 'admin'],
    admin_user_mfa_reset: ['Mereset verifikasi dua langkah', 'admin'],
    admin_user_deleted: ['Menghapus akun', 'admin'],
    admin_tenant_suspended: ['Menangguhkan tenant', 'admin'],
    admin_tenant_resumed: ['Mengaktifkan tenant', 'admin'],
    admin_provisioning_retried: ['Mengulang penyiapan tenant', 'admin'],
    admin_application_added: ['Menambah aplikasi ke katalog', 'admin'],
    admin_application_changed: ['Mengubah aplikasi', 'admin'],
    admin_application_priced: ['Mengubah harga aplikasi', 'admin'],
    admin_application_retired: ['Menghentikan penawaran aplikasi', 'admin'],
    admin_application_restored: ['Menawarkan aplikasi lagi', 'admin'],
    admin_client_registered: ['Mendaftarkan klien SSO', 'admin'],
    client_registered: ['Klien SSO terdaftar', 'client', Network],
    client_secret_rotated: ['Secret klien diganti', 'client', KeyRound],
    admin_client_changed: ['Mengubah klien SSO', 'admin'],
    admin_client_secret_rotated: ['Mengganti secret klien', 'admin'],
    admin_client_tokens_revoked: ['Mencabut semua token klien', 'admin'],
    admin_client_disabled: ['Menonaktifkan klien', 'admin'],
    admin_client_enabled: ['Mengaktifkan klien', 'admin'],
    admin_client_tested: ['Menguji pemberitahuan klien', 'admin'],
    admin_signing_key_rotated: ['Mengganti kunci tanda tangan', 'admin'],
    superadmin_granted: ['Mengangkat superadmin', 'admin'],
    superadmin_revoked: ['Mencabut superadmin', 'admin'],
    superadmin_confirmed: ['Mengonfirmasi dengan kode', 'admin'],
    register: ['Mendaftar', 'account', UserPlus],
    login: ['Masuk', 'account', LogIn],
    logout: ['Keluar', 'account', LogIn],
    login_failed: ['Gagal masuk', 'account', ShieldAlert],
    password_changed: ['Mengganti password', 'account'],
    password_reset: ['Mengatur ulang password', 'account'],
    email_changed: ['Mengganti email', 'account'],
    email_verified: ['Memverifikasi email', 'account'],
    passkey_added: ['Menambah passkey', 'account'],
    passkey_removed: ['Menghapus passkey', 'account'],
    social_linked: ['Menautkan akun sosial', 'account'],
    social_unlinked: ['Melepas akun sosial', 'account'],
    mfa_enabled: ['Mengaktifkan verifikasi dua langkah', 'account'],
    mfa_disabled: ['Mematikan verifikasi dua langkah', 'account'],
    mfa_failed: ['Kode verifikasi salah', 'account', ShieldAlert],
    mfa_recovery_used: ['Memakai kode pemulihan', 'account'],
    mfa_recovery_regenerated: ['Membuat kode pemulihan baru', 'account'],
    mfa_reset: ['Verifikasi dua langkah direset', 'account'],
    account_secured: ['Akun diamankan', 'account'],
    account_deleted: ['Akun dihapus', 'account'],
    suspended: ['Akun ditangguhkan', 'account'],
    unsuspended: ['Akun diaktifkan kembali', 'account'],
    tenant_created: ['Membuat tenant', 'tenant'],
    tenant_suspended: ['Menangguhkan tenant', 'tenant'],
    tenant_resumed: ['Membuka kembali tenant', 'tenant'],
    invoice_created: ['Membuat tagihan', 'tenant', Wallet],
    invoice_paid: ['Tagihan lunas', 'tenant', Wallet],
    application_activated: ['Mengaktifkan aplikasi', 'application'],
    application_disabled: ['Menonaktifkan aplikasi', 'application'],
};

export function describeAction(action: string): { label: string; kind: Kind; icon: LucideIcon } {
    const [label, kind, icon] = actions[action] ?? [action.replaceAll('_', ' '), 'system' as Kind];

    return { label, kind, icon: icon ?? kinds[kind].icon };
}
