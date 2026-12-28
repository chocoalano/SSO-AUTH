import { cn } from 'cn';
import {
    Fingerprint,
    History as HistoryIcon,
    KeyRound,
    Link2,
    LogIn,
    LogOut,
    Mail,
    ShieldAlert,
    ShieldCheck,
    ShieldOff,
    Unlink,
    UserPlus,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

import type { SecurityEvent } from '@/components/account/types';
import { clock, shortDate } from '@/components/console/time';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';

const events: Record<string, [string, LucideIcon, 'failure'?]> = {
    register: ['Akun dibuat', UserPlus],
    login: ['Masuk', LogIn],
    logout: ['Keluar', LogOut],
    login_failed: ['Percobaan masuk gagal', ShieldAlert, 'failure'],
    password_changed: ['Password diganti', KeyRound],
    password_reset: ['Password diatur ulang', KeyRound],
    email_changed: ['Email diganti', Mail],
    passkey_added: ['Passkey ditambahkan', Fingerprint],
    passkey_removed: ['Passkey dihapus', Fingerprint],
    social_linked: ['Cara masuk lain dihubungkan', Link2],
    social_unlinked: ['Cara masuk lain diputuskan', Unlink],
    mfa_enabled: ['Verifikasi dua langkah diaktifkan', ShieldCheck],
    mfa_disabled: ['Verifikasi dua langkah dimatikan', ShieldOff],
    mfa_failed: ['Kode verifikasi salah', ShieldAlert, 'failure'],
    mfa_recovery_used: ['Kode cadangan dipakai', KeyRound],
    mfa_recovery_regenerated: ['Kode cadangan dibuat ulang', KeyRound],
    mfa_reset: ['Verifikasi dua langkah direset pengelola', ShieldOff],
    account_secured: ['Akun diamankan pengelola', ShieldOff],
    unsuspended: ['Penangguhan akun dicabut', ShieldCheck],
};

export function History({ activity }: { activity: SecurityEvent[] }) {
    return (
        <Card>
            <CardHeader>
                <CardTitle>Aktivitas keamanan</CardTitle>
                <CardDescription>
                    15 kejadian terbaru. Jika ada yang bukan Anda, ganti password dan aktifkan verifikasi dua langkah.
                </CardDescription>
            </CardHeader>
            <CardContent>
                {activity.length === 0 ? (
                    <Empty className="border py-8">
                        <EmptyHeader>
                            <EmptyMedia variant="icon">
                                <HistoryIcon />
                            </EmptyMedia>
                            <EmptyTitle>Belum ada aktivitas</EmptyTitle>
                            <EmptyDescription>Masuk, keluar, dan perubahan keamanan dicatat di sini.</EmptyDescription>
                        </EmptyHeader>
                    </Empty>
                ) : (
                    <ol>
                        {activity.map((event) => {
                            const [label, Icon, failure] = events[event.action] ?? [event.action, HistoryIcon];

                            return (
                                <li key={event.id} className="group flex gap-3">
                                    <div className="flex flex-col items-center">
                                        <span
                                            className={cn(
                                                'flex size-8 shrink-0 items-center justify-center rounded-full border bg-background',
                                                failure && 'border-destructive/40 text-destructive',
                                            )}
                                        >
                                            <Icon className="size-4" />
                                        </span>
                                        <span className="w-px flex-1 bg-border group-last:hidden" />
                                    </div>
                                    <div className="flex min-w-0 flex-1 flex-wrap justify-between gap-x-4 pt-1 pb-5 text-sm group-last:pb-0">
                                        <div>
                                            <p className="font-medium">{label}</p>
                                            {event.ip && <p className="text-muted-foreground">Alamat IP {event.ip}</p>}
                                        </div>
                                        <time dateTime={event.at} className="text-muted-foreground tabular-nums">
                                            {shortDate(event.at)}, {clock(event.at)}
                                        </time>
                                    </div>
                                </li>
                            );
                        })}
                    </ol>
                )}
            </CardContent>
        </Card>
    );
}
