import { cn } from 'cn';
import { CircleCheck, CircleDashed } from 'lucide-react';

import type { AccountUser, SecurityEvent } from '@/components/account/types';
import { Person } from '@/components/console/person';
import { clock, shortDate } from '@/components/console/time';
import { StatusBadge } from '@/components/status-badge';
import { Card, CardContent } from '@/components/ui/card';
import { Progress } from '@/components/ui/progress';

interface Props {
    user: AccountUser;
    hasPassword: boolean;
    lastLogin: SecurityEvent | undefined;
}

/** Who this is, and how well the account is protected, before anything can be changed. */
export function Overview({ user, hasPassword, lastLogin }: Props) {
    const steps: [string, boolean][] = [
        ['Email terverifikasi', Boolean(user.email_verified_at)],
        ['Password dibuat', hasPassword],
        ['Verifikasi dua langkah aktif', Boolean(user.two_factor_confirmed_at)],
    ];
    const done = steps.filter(([, complete]) => complete).length;

    return (
        <Card className="overflow-hidden py-0 shadow-xs">
            <CardContent className="grid px-0 @3xl/main:grid-cols-[1fr_19rem]">
                <div className="grid content-between gap-6 p-6">
                    <div className="flex items-start gap-4">
                        <Person name={user.name} className="size-14 [&_span]:text-lg" />
                        <div className="min-w-0">
                            <h2 className="text-xl font-semibold tracking-tight text-balance break-words">
                                {user.name}
                            </h2>
                            <p className="mt-1 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                                <span className="break-all">{user.email}</span>
                                {user.email_verified_at ? (
                                    <StatusBadge tone="success">Terverifikasi</StatusBadge>
                                ) : (
                                    <StatusBadge tone="warning">Belum terverifikasi</StatusBadge>
                                )}
                            </p>
                        </div>
                    </div>

                    <dl className="grid gap-4 border-t pt-4 text-sm sm:grid-cols-2">
                        <div>
                            <dt className="text-muted-foreground">Bergabung</dt>
                            <dd className="mt-0.5 font-medium">{shortDate(user.created_at)}</dd>
                        </div>
                        <div>
                            <dt className="text-muted-foreground">Terakhir masuk</dt>
                            <dd className="mt-0.5 font-medium tabular-nums">
                                {lastLogin ? `${shortDate(lastLogin.at)}, ${clock(lastLogin.at)}` : 'Belum tercatat'}
                                {lastLogin?.ip && (
                                    <span className="block font-normal text-muted-foreground">
                                        dari alamat IP {lastLogin.ip}
                                    </span>
                                )}
                            </dd>
                        </div>
                    </dl>
                </div>

                <section
                    aria-labelledby="protection"
                    className="border-t bg-muted/50 p-6 @3xl/main:border-t-0 @3xl/main:border-l"
                >
                    <h3 id="protection" className="text-sm text-muted-foreground">
                        Perlindungan akun
                    </h3>
                    <p className="mt-1 text-2xl font-semibold tracking-tight tabular-nums">
                        {done} dari {steps.length}
                    </p>
                    <Progress value={(done / steps.length) * 100} aria-labelledby="protection" className="mt-3 h-1.5" />
                    <ul className="mt-4 grid gap-2 text-sm">
                        {steps.map(([label, complete]) => (
                            <li
                                key={label}
                                className={cn('flex items-center gap-2', !complete && 'text-muted-foreground')}
                            >
                                {complete ? (
                                    <CircleCheck className="size-4 shrink-0 text-emerald-600 dark:text-emerald-500" />
                                ) : (
                                    <CircleDashed className="size-4 shrink-0" />
                                )}
                                {label}
                                <span className="sr-only">{complete ? ': selesai' : ': belum'}</span>
                            </li>
                        ))}
                    </ul>
                </section>
            </CardContent>
        </Card>
    );
}
