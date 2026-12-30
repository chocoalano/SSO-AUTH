import { useState } from 'react';

import { rupiah } from '@/components/console/money';
import { shortDate } from '@/components/console/time';
import { EDITIONS } from '@/components/panda/license';
import type { License, Refund } from '@/components/panda/license';
import { OrderBadge } from '@/components/panda/order';
import type { Order, Review } from '@/components/panda/order';
import { Notice } from '@/components/notice';
import { Change, ChangeDialog } from '@/components/superadmin/change';
import { Fact, Facts, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

const reviews: Record<Review, string> = {
    mismatched: 'Jumlah atau merchant yang dibayar tidak cocok dengan tagihannya, jadi tidak diterapkan.',
    duplicate: 'Pembeli sudah punya lisensi berjalan untuk domain ini, jadi tidak ada lisensi baru yang dibuat.',
    changed: 'Varian atau tanggal habis lisensinya berubah sejak tagihan dibuat, jadi tidak diterapkan.',
    revoked: 'Lisensinya sudah dicabut saat uangnya masuk, jadi tidak diterapkan.',
    refunding: 'Refund lisensinya sedang diajukan saat uangnya masuk, jadi tidak diterapkan.',
    reversed: 'Uangnya kembali ke pembeli lewat Midtrans, semua atau sebagian. Lisensinya tidak dicabut sendiri.',
};

export interface ReviewedOrder extends Order {
    /** What the buyer holds, for a payment that never got a license. */
    candidates?: License[];
}

/** Orders as the operator sees them: how they were paid, and what still needs a look. */
export function OrderList({ admin, orders }: { admin: Admin; orders: ReviewedOrder[] }) {
    return (
        <ul className="divide-y">
            {orders.map((order) => (
                <li key={order.number} className="grid gap-2 py-3 text-sm first:pt-0 last:pb-0">
                    <div className="flex flex-wrap items-start justify-between gap-3">
                        <div className="min-w-0">
                            <p className="font-medium">
                                {order.description}
                                {order.domain && ` · ${order.domain}`}
                            </p>
                            <p className="break-words text-muted-foreground">
                                {order.number} · {order.buyerEmail} · {shortDate(order.createdAt)}
                                {order.paymentType && ` · ${order.paymentType}`}
                            </p>
                            {order.returnedAmount > 0 && order.status !== 'refunded' && (
                                <p>{rupiah(order.returnedAmount)} sudah kembali ke pembeli lewat Midtrans.</p>
                            )}
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="font-semibold tabular-nums">{rupiah(order.amount)}</span>
                            {order.sandbox && <StatusBadge tone="neutral">Uji coba</StatusBadge>}
                            <OrderBadge order={order} />
                        </div>
                    </div>
                    {order.review && (
                        <Notice tone="warning" title="Perlu ditinjau">
                            <p>{reviews[order.review]}</p>
                            <ReviewButton admin={admin} order={order} />
                        </Notice>
                    )}
                </li>
            ))}
        </ul>
    );
}

function ReviewButton({ admin, order }: { admin: Admin; order: ReviewedOrder }) {
    const [open, setOpen] = useState(false);
    const [resolution, setResolution] = useState('');
    const [license, setLicense] = useState('');
    const candidates = order.candidates ?? [];
    /** Money that is kept has to be for a license, or the buyer can't ask for it back later. */
    const needsLicense = resolution === 'handled' && order.licenseId === null && order.status !== 'refunded';

    return (
        <>
            <Button
                variant="outline"
                size="sm"
                className="mt-2"
                onClick={() => {
                    setResolution('');
                    setLicense('');
                    setOpen(true);
                }}
            >
                Tutup tinjauan
            </Button>
            <ChangeDialog
                admin={admin}
                open={open}
                onOpenChange={setOpen}
                title="Tutup tinjauan pembayaran?"
                description={`${order.number}, ${rupiah(order.amount)}. Lakukan dulu tindakannya; tombol ini hanya mencatatnya.`}
                action="Tutup tinjauan"
                method="post"
                url={`/superadmin/panda-orders/${order.number}/review`}
                data={needsLicense ? { resolution, license: Number(license) } : { resolution }}
                ready={resolution !== '' && (!needsLicense || license !== '')}
            >
                <Field className="gap-2">
                    <FieldLabel htmlFor="review-resolution">Yang sudah dilakukan</FieldLabel>
                    <Select value={resolution} onValueChange={setResolution}>
                        <SelectTrigger id="review-resolution" className="w-full">
                            <SelectValue placeholder="Pilih" />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="handled">Sudah ditangani di lisensinya</SelectItem>
                            <SelectItem value="returned">Uang dikembalikan ke pembeli</SelectItem>
                        </SelectContent>
                    </Select>
                </Field>
                {needsLicense && candidates.length === 0 && (
                    <Notice tone="warning">
                        {order.buyerEmail} belum punya lisensi. Buat dulu lewat “Buat key” dengan email itu, lalu tutup
                        tinjauan ini.
                    </Notice>
                )}
                {needsLicense && candidates.length > 0 && (
                    <Field className="gap-2">
                        <FieldLabel htmlFor="review-license">Lisensi yang dibayar</FieldLabel>
                        <Select value={license} onValueChange={setLicense}>
                            <SelectTrigger id="review-license" className="w-full">
                                <SelectValue placeholder="Pilih" />
                            </SelectTrigger>
                            <SelectContent>
                                {candidates.map((candidate) => (
                                    <SelectItem key={candidate.id} value={String(candidate.id)}>
                                        #{candidate.id} {candidate.domain ?? 'tanpa domain'},{' '}
                                        {EDITIONS[candidate.edition].label}, sampai {shortDate(candidate.endsAt)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <FieldDescription>Refund pembayaran ini nanti diajukan dari lisensi itu.</FieldDescription>
                    </Field>
                )}
            </ChangeDialog>
        </>
    );
}

export interface BankAccount {
    bank: string;
    number: string;
    holder: string;
}

/** A buyer's open request for their money, and the steps of returning it. */
export function RefundPanel({
    admin,
    path,
    refund,
    destination,
}: {
    admin: Admin;
    /** The license's address. */
    path: string;
    refund: Refund;
    /** Only while the money is being sent. */
    destination: BankAccount | null;
}) {
    const sending = refund.status === 'processing';
    const owed = refund.amount ?? 0;
    const age = Math.floor((admin.now - Date.parse(refund.created_at) / 1000) / 86_400);

    return (
        <Card className="border-primary">
            <CardHeader>
                <CardTitle>{sending ? 'Refund sedang diproses' : 'Refund diajukan'}</CardTitle>
                <CardDescription>
                    {age === 0 ? 'Hari ini' : `${age} hari lalu`} oleh {refund.buyer_email}. Uangnya perlu dikirim
                    paling lama 7 hari kerja sejak diajukan.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-5">
                <Facts>
                    <Fact label="Diajukan">{when(refund.created_at)}</Fact>
                    <Fact label="Hak pembeli">
                        {refund.by_right ? 'Tanpa alasan, tidak bisa ditolak' : 'Perlu dinilai'}
                    </Fact>
                    {refund.reason && <Fact label="Alasan pembeli">{refund.reason}</Fact>}
                    {refund.note && <Fact label="Pesan terakhir ke pembeli">{refund.note}</Fact>}
                    {sending && (
                        <Fact label="Harus dikembalikan">
                            {owed > 0 ? rupiah(owed) : 'Tidak ada, sudah kembali lewat Midtrans'}
                        </Fact>
                    )}
                    {destination && (
                        <Fact label="Rekening tujuan">
                            {destination.bank} {destination.number}, atas nama {destination.holder}
                        </Fact>
                    )}
                </Facts>
                <p className="text-sm text-muted-foreground">
                    {sending &&
                        owed === 0 &&
                        'Tidak ada yang perlu dikirim lagi. Selesaikan refund untuk mencabut key.'}
                    {sending &&
                        owed > 0 &&
                        'Transfer ke rekening di atas, atau kembalikan lewat dasbor Midtrans bila dibayar dengan kartu atau dompet digital. Transfer bank tidak bisa dikembalikan lewat Midtrans.'}
                    {!sending &&
                        'Rekening tujuan terlihat setelah Anda menekan Proses. Sejak itu pembeli tidak bisa lagi menarik atau mengubah pengajuannya.'}
                </p>
                <div className="flex flex-wrap gap-2">
                    {sending ? (
                        <>
                            <CompleteRefund admin={admin} path={path} refund={refund} />
                            <Change
                                admin={admin}
                                label="Rekening salah"
                                title="Kembalikan ke pembeli?"
                                description="Pembeli diminta membetulkan rekeningnya. Alasan di bawah dikirim ke pembeli lewat email."
                                action="Kembalikan ke pembeli"
                                method="delete"
                                url={`${path}/refund/processing`}
                            />
                        </>
                    ) : (
                        <Change
                            admin={admin}
                            label="Proses"
                            title="Proses refund ini?"
                            description="Rekening tujuannya terlihat, dan pembeli tidak bisa lagi menarik pengajuannya."
                            method="post"
                            url={`${path}/refund/processing`}
                            button={{ variant: 'default' }}
                        />
                    )}
                    {!refund.by_right && (
                        <Change
                            admin={admin}
                            label="Tolak"
                            destructive
                            title="Tolak refund ini?"
                            description="Lisensinya tetap berlaku. Alasan di bawah dikirim ke pembeli lewat email."
                            method="post"
                            url={`${path}/refund/rejection`}
                        />
                    )}
                </div>
            </CardContent>
        </Card>
    );
}

function CompleteRefund({ admin, path, refund }: { admin: Admin; path: string; refund: Refund }) {
    const paid = refund.amount ?? 0;
    /** What is owed by right is all of it. */
    const mayChoose = !refund.by_right && paid > 0;
    const [open, setOpen] = useState(false);
    const [amount, setAmount] = useState('');

    return (
        <>
            <Button
                size="sm"
                onClick={() => {
                    setAmount(String(paid));
                    setOpen(true);
                }}
            >
                {paid > 0 ? 'Uang sudah dikirim' : 'Selesaikan refund'}
            </Button>
            <ChangeDialog
                admin={admin}
                open={open}
                onOpenChange={setOpen}
                title="Selesaikan refund?"
                description={
                    mayChoose
                        ? 'Key dicabut dan rekening tujuan dihapus. Tidak bisa dibatalkan.'
                        : `${paid > 0 ? `${rupiah(paid)} sudah dikirim` : 'Uangnya sudah kembali lewat Midtrans'}. Key dicabut dan rekening tujuan dihapus. Tidak bisa dibatalkan.`
                }
                action="Selesaikan refund"
                method="post"
                url={`${path}/refund/completion`}
                data={mayChoose ? { amount: Number(amount) } : {}}
                ready={!mayChoose || (Number(amount) >= 1 && Number(amount) <= paid)}
                destructive
            >
                {mayChoose && (
                    <Field className="gap-2">
                        <FieldLabel htmlFor="refund-amount">Jumlah yang dikirim (rupiah)</FieldLabel>
                        <Input
                            id="refund-amount"
                            inputMode="numeric"
                            value={amount}
                            onChange={(event) => setAmount(event.target.value.replace(/\D/g, ''))}
                        />
                        <FieldDescription>Paling banyak {rupiah(paid)}.</FieldDescription>
                    </Field>
                )}
            </ChangeDialog>
        </>
    );
}
