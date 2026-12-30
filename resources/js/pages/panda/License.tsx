import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { rupiah } from '@/components/console/money';
import { clock, shortDate } from '@/components/console/time';
import type { ConsoleShell } from '@/components/console/types';
import { Notice } from '@/components/notice';
import { ChangeDomain, Renew, ReplaceKey, RevealKey, Upgrade } from '@/components/panda/actions';
import { EDITIONS, ENDING_DAYS, ENV_NAME, StandingBadge, daysLeft } from '@/components/panda/license';
import type { License as LicenseRow, Refund, Shop } from '@/components/panda/license';
import { OrderTable } from '@/components/panda/order';
import type { Order } from '@/components/panda/order';
import { RefundCard } from '@/components/panda/refund';
import type { RefundOffer } from '@/components/panda/refund';
import { CodeBlock } from '@/components/superadmin/code';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    shop: Shop;
    seller: { email: string | null; phone: string | null };
    now: number;
    license: LicenseRow;
    /** What moving to SaaS costs now, or `null` when it can't. */
    upgrade: number | null;
    /** From when the domain can be changed, or `null` when it can now. */
    movableFrom: string | null;
    orders: Order[];
    refundOffer: RefundOffer | null;
    refund: Refund | null;
}

export default function License(props: Props) {
    const { shop, now, license, upgrade, movableFrom, orders, refund } = props;
    const revoked = license.standing === 'revoked';
    const refunding = refund?.status === 'requested' || refund?.status === 'processing';
    const buyable = shop.open && !revoked && !refunding;
    const days = daysLeft(license, now);

    return (
        <ConsoleLayout
            title={license.domain ?? 'Domain belum diisi'}
            subtitle={
                license.standing === 'active'
                    ? `${EDITIONS[license.edition].label}, sampai ${shortDate(license.endsAt)} (${days} hari lagi)`
                    : EDITIONS[license.edition].label
            }
            parent={{ label: 'Panda Panel', href: '/panda-panel' }}
            actions={
                <div className="flex items-center gap-3">
                    <StandingBadge license={license} now={now} />
                    {buyable && <Renew license={license} shop={shop} />}
                </div>
            }
        >
            <div className="grid gap-5">
                <Warnings {...props} />

                {!revoked && <InstallCard license={license} />}

                <Card>
                    <CardHeader>
                        <CardTitle>Lisensi</CardTitle>
                        <CardDescription>
                            Atas nama {license.holderName}, {license.holderEmail}.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <dl className="divide-y">
                            <Row
                                label="Domain production"
                                hint={
                                    movableFrom && !revoked
                                        ? `Bisa diganti lagi mulai ${shortDate(movableFrom)}.`
                                        : license.domain && 'Berlaku juga di semua subdomainnya.'
                                }
                                action={!revoked && !movableFrom && <ChangeDomain license={license} />}
                            >
                                {license.domain ?? 'Belum diisi'}
                            </Row>
                            <Row
                                label="Varian"
                                hint={
                                    upgrade !== null && buyable
                                        ? `Naik ke SaaS untuk sisa masa berlaku: ${rupiah(upgrade)}.`
                                        : EDITIONS[license.edition].hint
                                }
                                action={
                                    upgrade !== null &&
                                    buyable && <Upgrade license={license} shop={shop} amount={upgrade} />
                                }
                            >
                                {EDITIONS[license.edition].label}
                            </Row>
                            <Row label="Mulai">{shortDate(license.startsAt)}</Row>
                            <Row
                                label="Berlaku sampai"
                                hint={
                                    !revoked &&
                                    'Tidak diperpanjang sendiri. Pengingat dikirim lewat email 14, 7, dan 1 hari sebelumnya.'
                                }
                            >
                                {shortDate(license.endsAt)}, {clock(license.endsAt)}
                            </Row>
                        </dl>
                    </CardContent>
                </Card>

                {orders.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Tagihan</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <OrderTable orders={orders} />
                        </CardContent>
                    </Card>
                )}

                <RefundCard license={license} refund={refund} offer={props.refundOffer} />
            </div>
        </ConsoleLayout>
    );
}

/** What keeps the key from working, or soon will. */
function Warnings({ shop, seller, now, license, refund }: Props) {
    const contact = [seller.email, seller.phone].filter(Boolean).join(' atau ');
    const ending = license.standing === 'active' && daysLeft(license, now) <= ENDING_DAYS;

    return (
        <>
            {license.revokedAt && (
                <Notice tone="danger" title="Lisensi ini dicabut">
                    Sejak {shortDate(license.revokedAt)} key-nya ditolak di production.
                    {refund?.status !== 'completed' &&
                        (contact
                            ? ` Bila menurut Anda ini keliru, hubungi ${contact}.`
                            : ' Bila menurut Anda ini keliru, hubungi penjual.')}
                </Notice>
            )}
            {license.standing === 'expired' && (
                <Notice tone="danger" title={`Masa berlakunya habis ${shortDate(license.endsAt)}`}>
                    Panel di production terkunci sampai lisensi diperpanjang. Data dan bagian lain aplikasi Anda tidak
                    terpengaruh.
                </Notice>
            )}
            {ending && (
                <Notice tone="warning" title={`Masa berlakunya habis ${daysLeft(license, now)} hari lagi`}>
                    Tidak ada masa tenggang: panel di production terkunci setelah {shortDate(license.endsAt)},{' '}
                    {clock(license.endsAt)}.
                </Notice>
            )}
            {(ending || license.standing === 'expired') && !shop.open && (
                <Notice>
                    Perpanjangan lewat halaman ini belum dibuka. Hubungi {contact || 'penjual'} untuk memperpanjang.
                </Notice>
            )}
            {!license.domain && !license.revokedAt && (
                <Notice tone="warning" title="Domain belum diisi">
                    Key ini ditolak di production sampai domainnya diisi.
                </Notice>
            )}
            {license.mismatchedAt && !license.revokedAt && (
                <Notice tone="warning" title="Key pernah dipakai di domain lain">
                    Terakhir di {license.mismatchedHost} pada {shortDate(license.mismatchedAt)}, dan ditolak. Bila itu
                    bukan milik Anda, key mungkin bocor: ganti key.
                </Notice>
            )}
        </>
    );
}

function InstallCard({ license }: { license: LicenseRow }) {
    /** Only right after the key was made or asked for. */
    const { licenseKey } = usePage().flash;
    const shown = typeof licenseKey === 'string';

    return (
        <Card>
            <CardHeader>
                <CardTitle>Pasang di .env</CardTitle>
                <CardDescription>
                    Taruh baris ini di berkas .env aplikasi Laravel Anda. Bila server memakai cache konfigurasi,
                    jalankan <code className="font-mono text-xs">php artisan config:cache</code> setelahnya.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4 text-sm">
                {shown ? (
                    <>
                        <CodeBlock file=".env" code={`${ENV_NAME}=${licenseKey}`} />
                        <p className="text-muted-foreground">
                            Salin sekarang. Key lengkap hilang begitu halaman ini ditinggalkan atau dimuat ulang.
                        </p>
                    </>
                ) : (
                    <p className="rounded-lg border bg-muted/40 p-3 font-mono text-xs break-all">
                        {ENV_NAME}=panda_••••••••{license.keyHint}
                    </p>
                )}
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <p className="text-muted-foreground">
                        {license.lastCheckedAt
                            ? `Terakhir dicek ${shortDate(license.lastCheckedAt)}, ${clock(license.lastCheckedAt)}, dari ${license.lastCheckedHost}${license.lastCheckedVersion ? `, versi ${license.lastCheckedVersion}` : ''}.`
                            : 'Belum pernah dicek dari production.'}
                    </p>
                    <div className="flex flex-wrap gap-2">
                        {!shown && <RevealKey license={license} />}
                        <ReplaceKey license={license} />
                    </div>
                </div>
            </CardContent>
        </Card>
    );
}

function Row({
    label,
    hint,
    action,
    children,
}: {
    label: string;
    hint?: ReactNode;
    action?: ReactNode;
    children: ReactNode;
}) {
    return (
        <div className="flex flex-wrap items-center justify-between gap-3 py-4 first:pt-0 last:pb-0">
            <div className="min-w-0 text-sm">
                <dt className="text-xs text-muted-foreground">{label}</dt>
                <dd className="mt-0.5">
                    <span className="font-medium break-words">{children}</span>
                    {hint && <span className="mt-0.5 block text-muted-foreground">{hint}</span>}
                </dd>
            </div>
            {action}
        </div>
    );
}
