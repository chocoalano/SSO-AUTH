import { Link } from '@inertiajs/react';
import { cn } from 'cn';
import type { LucideIcon } from 'lucide-react';
import { Inbox } from 'lucide-react';
import type { ReactNode } from 'react';

import { clock, shortDate } from '@/components/console/time';
import { describeAction, kinds } from '@/components/superadmin/labels';
import type { EventRow } from '@/components/superadmin/types';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';

export function Blank({
    icon: Icon = Inbox,
    title,
    children,
}: {
    icon?: LucideIcon;
    title: string;
    children?: ReactNode;
}) {
    return (
        <Empty className="border border-dashed">
            <EmptyHeader>
                <EmptyMedia variant="icon">
                    <Icon />
                </EmptyMedia>
                <EmptyTitle>{title}</EmptyTitle>
                {children && <EmptyDescription>{children}</EmptyDescription>}
            </EmptyHeader>
        </Empty>
    );
}

export const when = (value: string | null) => (value ? `${shortDate(value)}, ${clock(value)}` : '—');

/** A label above its value, for the facts of one record. */
export function Facts({ children, className }: { children: ReactNode; className?: string }) {
    return <dl className={cn('grid gap-x-6 gap-y-4 sm:grid-cols-2', className)}>{children}</dl>;
}

export function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="min-w-0">
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="mt-0.5 text-sm font-medium break-words">{children}</dd>
        </div>
    );
}

export const tenantTone: Record<string, [Tone, string]> = {
    active: ['success', 'Aktif'],
    requested: ['warning', 'Menunggu'],
    provisioning: ['warning', 'Disiapkan'],
    failed: ['danger', 'Gagal disiapkan'],
    suspended: ['neutral', 'Ditangguhkan'],
};

export function TenantStatusBadge({ status }: { status: string }) {
    const [tone, text] = tenantTone[status] ?? ['neutral', status];

    return <StatusBadge tone={tone}>{text}</StatusBadge>;
}

/** What operators and people did, newest first, with the reason an operator gave. */
export function Timeline({ events, empty = 'Belum ada catatan.' }: { events: EventRow[]; empty?: string }) {
    if (events.length === 0) {
        return <p className="py-6 text-center text-sm text-muted-foreground">{empty}</p>;
    }

    return (
        <ol className="divide-y">
            {events.map((event) => {
                const { label, kind, icon: Icon } = describeAction(event.action);

                return (
                    <li key={event.id} className="flex items-start gap-3 py-3 first:pt-0 last:pb-0">
                        <span
                            className={cn(
                                'flex size-8 shrink-0 items-center justify-center rounded-full border bg-muted',
                                kind === 'admin' && 'border-primary/30 bg-primary/10 text-primary',
                            )}
                        >
                            <Icon className="size-4" />
                            <span className="sr-only">{kinds[kind].label}</span>
                        </span>
                        <div className="min-w-0 flex-1 text-sm">
                            <p className="font-medium">
                                {label}
                                {event.target && (
                                    <span className="font-normal break-words text-muted-foreground">
                                        {' '}
                                        · {event.target}
                                    </span>
                                )}
                            </p>
                            <p className="text-muted-foreground">
                                oleh {event.actor ?? 'Sistem'}
                                {event.tenant && (
                                    <>
                                        {' '}
                                        di{' '}
                                        <Link
                                            href={`/superadmin/tenants/${event.tenant.slug}`}
                                            className="underline underline-offset-4"
                                        >
                                            {event.tenant.name}
                                        </Link>
                                    </>
                                )}
                            </p>
                            {event.reason && (
                                <p className="mt-1 rounded-md border-l-2 border-primary/40 bg-muted/50 px-2 py-1 text-muted-foreground">
                                    “{event.reason}”
                                </p>
                            )}
                        </div>
                        <time dateTime={event.at} className="shrink-0 text-right text-xs text-muted-foreground">
                            <span className="block">{shortDate(event.at)}</span>
                            {clock(event.at)}
                        </time>
                    </li>
                );
            })}
        </ol>
    );
}
