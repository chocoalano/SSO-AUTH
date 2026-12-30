import { router } from '@inertiajs/react';

import { rupiah } from '@/components/console/money';
import { shortDate } from '@/components/console/time';
import { Confirm } from '@/components/confirm';
import { TextField } from '@/components/fields';
import { Notice } from '@/components/notice';
import { Password } from '@/components/panda/actions';
import { FormDialog } from '@/components/panda/form';
import type { License, Refund } from '@/components/panda/license';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldError, FieldLabel } from '@/components/ui/field';
import { Textarea } from '@/components/ui/textarea';

export interface RefundOffer {
    amount: number;
    /** Until when no reason is needed, or `null` when one is. */
    byRightUntil: string | null;
}

export function RefundCard({
    license,
    refund,
    offer,
}: {
    license: License;
    refund: Refund | null;
    offer: RefundOffer | null;
}) {
    const open = refund?.status === 'requested' || refund?.status === 'processing';
    const settled = refund?.status === 'completed' || refund?.status === 'rejected';
    if (!open && !settled && !offer) {
        return null;
    }

    return (
        <Card>
            <CardHeader>
                <CardTitle>Refund</CardTitle>
            </CardHeader>
            <CardContent className="grid gap-4 text-sm">
                {refund?.status === 'requested' && <Requested license={license} refund={refund} />}
                {refund?.status === 'processing' && (
                    <p>
                        Uangnya sedang kami kirim, jadi pengajuan ini tidak bisa diubah atau ditarik lagi. Kami kabari
                        lewat email begitu selesai.
                    </p>
                )}
                {refund?.status === 'completed' && (
                    <p>
                        {refund.amount ? rupiah(refund.amount) : 'Uang Anda'} sudah dikembalikan
                        {refund.decided_at && ` pada ${shortDate(refund.decided_at)}`}, dan lisensinya berakhir.
                    </p>
                )}
                {refund?.status === 'rejected' && (
                    <Notice title="Pengajuan sebelumnya ditolak">{refund.note ?? 'Hubungi penjual.'}</Notice>
                )}
                {!open && offer && <Offered license={license} offer={offer} />}
            </CardContent>
        </Card>
    );
}

function Offered({ license, offer }: { license: License; offer: RefundOffer }) {
    return (
        <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="max-w-prose min-w-0">
                {offer.byRightUntil ? (
                    <>
                        Bisa diajukan tanpa alasan sampai {shortDate(offer.byRightUntil)}. Anda menerima kembali{' '}
                        {rupiah(offer.amount)}.
                    </>
                ) : (
                    'Bisa diajukan bila Panda Panel cacat atau tidak sesuai dengan yang dijanjikan.'
                )}
            </p>
            <FormDialog
                trigger={
                    <Button variant="outline" size="sm">
                        Ajukan refund
                    </Button>
                }
                title="Ajukan refund"
                description="Uangnya dikirim paling lama 7 hari kerja. Key tetap berlaku sampai refund selesai, lalu dicabut."
                action={`/panda-panel/licenses/${license.id}/refund`}
                submit="Ajukan refund"
                destructive
            >
                {(errors) => (
                    <>
                        <AccountFields errors={errors} />
                        <Field data-invalid={errors.reason ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="refund-reason">
                                {offer.byRightUntil
                                    ? 'Alasan (boleh dikosongkan)'
                                    : 'Apa yang cacat atau tidak sesuai?'}
                            </FieldLabel>
                            <Textarea
                                id="refund-reason"
                                name="reason"
                                rows={3}
                                maxLength={1000}
                                aria-invalid={errors.reason ? true : undefined}
                            />
                            {errors.reason && <FieldError>{errors.reason}</FieldError>}
                        </Field>
                        <Password error={errors.current_password} />
                    </>
                )}
            </FormDialog>
        </div>
    );
}

function Requested({ license, refund }: { license: License; refund: Refund }) {
    const action = `/panda-panel/licenses/${license.id}/refund`;

    return (
        <>
            {refund.note && (
                <Notice tone="warning" title="Rekeningnya perlu dibetulkan">
                    {refund.note}
                </Notice>
            )}
            <p>
                Diajukan {shortDate(refund.created_at)}. Uangnya dikirim paling lama 7 hari kerja sejak itu, dan key
                tetap berlaku sampai refund selesai.
            </p>
            <div className="flex flex-wrap gap-2">
                <FormDialog
                    trigger={
                        <Button variant="outline" size="sm">
                            Betulkan rekening
                        </Button>
                    }
                    title="Betulkan rekening tujuan"
                    description="Menggantikan rekening yang Anda isi sebelumnya."
                    action={action}
                    method="put"
                    submit="Simpan rekening"
                >
                    {(errors) => (
                        <>
                            <AccountFields errors={errors} />
                            <Password error={errors.current_password} />
                        </>
                    )}
                </FormDialog>
                <Confirm
                    trigger={
                        <Button variant="outline" size="sm">
                            Tarik pengajuan
                        </Button>
                    }
                    title="Tarik pengajuan refund?"
                    description="Lisensinya berjalan seperti biasa. Refund tanpa alasan hanya bisa diajukan lagi dalam 14 hari sejak pembelian."
                    action="Tarik pengajuan"
                    onConfirm={() => router.delete(action, { preserveScroll: true })}
                />
            </div>
        </>
    );
}

function AccountFields({ errors }: { errors: Partial<Record<string, string>> }) {
    return (
        <>
            <TextField label="Bank" name="bank" placeholder="BCA" error={errors.bank} />
            <TextField
                label="Nomor rekening"
                name="account_number"
                inputMode="numeric"
                autoComplete="off"
                error={errors.account_number}
            />
            <TextField
                label="Nama pemilik rekening"
                name="account_holder"
                autoComplete="off"
                error={errors.account_holder}
            />
        </>
    );
}
