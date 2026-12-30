import { Form } from '@inertiajs/react';
import { useState } from 'react';

import { PasswordField, SubmitButton } from '@/components/fields';
import { Notice } from '@/components/notice';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';

export interface Deletion {
    blockedBy: string[];
    closing: string[];
    /** How many running Panda Panel licenses nobody will manage any more. */
    licenses: number;
    /** Whether any were bought, which stays on record. */
    purchases: boolean;
}

export function DeleteAccount({ deletion, hasPassword }: { deletion: Deletion; hasPassword: boolean }) {
    const blocked = deletion.blockedBy.length > 0;

    return (
        <Card>
            <CardHeader>
                <CardTitle>Hapus akun</CardTitle>
                <CardDescription>
                    Data pribadi Anda dihapus dan aplikasi yang tersambung diberi tahu. Tidak bisa dibatalkan.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
                {blocked && (
                    <Notice tone="warning">
                        Anda satu-satunya pemilik {deletion.blockedBy.join(', ')}. Jadikan anggota lain pemilik dulu.
                    </Notice>
                )}
                {!hasPassword && (
                    <p className="text-sm text-muted-foreground">
                        Buat password dulu lewat “Lupa password” untuk bisa menghapus akun.
                    </p>
                )}
                <div>{!blocked && hasPassword && <ConfirmDeletion deletion={deletion} />}</div>
            </CardContent>
        </Card>
    );
}

function ConfirmDeletion({ deletion: { closing, licenses, purchases } }: { deletion: Deletion }) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                <Button variant="destructive" size="sm">
                    Hapus akun saya
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Hapus akun untuk selamanya?</DialogTitle>
                    <DialogDescription>Anda langsung keluar, dan akun ini tidak bisa dikembalikan.</DialogDescription>
                </DialogHeader>
                {closing.length > 0 && (
                    <Notice tone="warning">
                        {closing.join(', ')} tidak punya anggota lain, sehingga ikut ditutup.
                    </Notice>
                )}
                {licenses > 0 && (
                    <Notice tone="warning">
                        {licenses} lisensi Panda Panel tetap berlaku sampai habis, tetapi tidak bisa Anda urus lagi.
                    </Notice>
                )}
                {purchases && (
                    <Notice>
                        Catatan pembelian Panda Panel, dengan nama dan email Anda, disimpan sebagai bukti transaksi.
                    </Notice>
                )}
                <Form action="/account" method="delete" noValidate resetOnError className="grid gap-4">
                    {({ errors, processing }) => (
                        <>
                            {errors.account && <Notice tone="danger">{errors.account}</Notice>}
                            <PasswordField
                                label="Password sekarang"
                                name="current_password"
                                id="delete_current_password"
                                autoComplete="current-password"
                                error={errors.current_password}
                            />
                            <DialogFooter>
                                <DialogClose asChild>
                                    <Button type="button" variant="ghost">
                                        Batal
                                    </Button>
                                </DialogClose>
                                <SubmitButton processing={processing} size="default" variant="destructive">
                                    Hapus akun
                                </SubmitButton>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
