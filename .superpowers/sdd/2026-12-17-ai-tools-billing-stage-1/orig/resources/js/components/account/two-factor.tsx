import { Form, Link } from '@inertiajs/react';
import { QRCodeSVG } from 'qrcode.react';
import { useState } from 'react';

import { CopyButton } from '@/components/console/copy-button';
import { shortDate } from '@/components/console/time';
import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';

export interface TwoFactor {
    enabled: boolean;
    required: boolean;
    setup: { uri: string; secret: string } | null;
    recoveryCodes: string[] | null;
    recoveryCodesLeft: number;
}

interface Props {
    twoFactor: TwoFactor;
    since: string | null;
    hasPassword: boolean;
    emailVerified: boolean;
}

export function TwoFactorCard({ twoFactor, since, hasPassword, emailVerified }: Props) {
    const { enabled, setup, recoveryCodes, recoveryCodesLeft } = twoFactor;

    return (
        <Card>
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    Verifikasi dua langkah
                    {enabled ? (
                        <StatusBadge tone="success">Aktif</StatusBadge>
                    ) : (
                        <StatusBadge tone="neutral">Belum aktif</StatusBadge>
                    )}
                </CardTitle>
                <CardDescription>
                    Selain password, masuk memerlukan kode 6 angka dari aplikasi authenticator di ponsel Anda.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid justify-items-start gap-4">
                {!emailVerified ? (
                    <p className="text-sm text-muted-foreground">Verifikasi email dulu untuk mengaktifkannya.</p>
                ) : enabled ? (
                    <>
                        {recoveryCodes && <RecoveryCodes codes={recoveryCodes} />}
                        <p className="text-sm text-muted-foreground">
                            {since && `Aktif sejak ${shortDate(since)}. `}
                            <span className={recoveryCodesLeft <= 2 ? 'font-medium text-destructive' : undefined}>
                                {recoveryCodesLeft} kode cadangan tersisa.
                            </span>
                        </p>
                        <Manage />
                    </>
                ) : setup ? (
                    <Confirmation setup={setup} hasPassword={hasPassword} />
                ) : (
                    <Form action="/account/two-factor" method="post" options={{ preserveScroll: true }}>
                        {({ processing }) => (
                            <SubmitButton processing={processing} size="default">
                                Aktifkan
                            </SubmitButton>
                        )}
                    </Form>
                )}
            </CardContent>
        </Card>
    );
}

function Confirmation({ setup, hasPassword }: { setup: NonNullable<TwoFactor['setup']>; hasPassword: boolean }) {
    return (
        <>
            <p className="text-sm">
                1. Pindai kode ini dengan Google Authenticator, Microsoft Authenticator, atau aplikasi sejenis.
            </p>
            {/* Cameras need dark modules on a light ground, in either theme. */}
            <div className="rounded-lg border bg-white p-3">
                <QRCodeSVG value={setup.uri} size={176} title="Kode QR untuk aplikasi authenticator" />
            </div>
            <p className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                Tidak bisa memindai? Ketik kunci ini:
                <code className="rounded bg-muted px-1.5 py-0.5 font-mono break-all text-foreground">
                    {setup.secret}
                </code>
                <CopyButton text={setup.secret} label="Salin kunci" />
            </p>
            <p className="text-sm">2. Masukkan kode yang muncul di aplikasi.</p>
            <Form
                action="/account/two-factor/confirmation"
                method="post"
                noValidate
                resetOnError
                options={{ preserveScroll: true }}
                className="grid w-full max-w-xs justify-items-start gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Kode 6 angka"
                            name="code"
                            inputMode="numeric"
                            autoComplete="one-time-code"
                            error={errors.code}
                        />
                        {hasPassword && (
                            <PasswordField
                                label="Password sekarang"
                                name="current_password"
                                id="two_factor_password"
                                autoComplete="current-password"
                                error={errors.current_password}
                            />
                        )}
                        <div className="flex items-center gap-2">
                            <SubmitButton processing={processing} size="default">
                                Konfirmasi
                            </SubmitButton>
                            <Button asChild variant="ghost">
                                <Link href="/account/two-factor" method="delete" as="button" preserveScroll>
                                    Batal
                                </Link>
                            </Button>
                        </div>
                    </>
                )}
            </Form>
        </>
    );
}

function RecoveryCodes({ codes }: { codes: string[] }) {
    return (
        <Notice tone="warning" title="Simpan kode cadangan ini sekarang">
            <p>
                Dipakai jika ponsel Anda hilang. Setiap kode hanya berlaku sekali, dan daftar ini tidak akan ditampilkan
                lagi.
            </p>
            <ul className="mt-3 grid grid-cols-2 gap-x-6 gap-y-1 font-mono">
                {codes.map((code) => (
                    <li key={code}>{code}</li>
                ))}
            </ul>
            <p className="mt-3 flex items-center gap-1">
                Salin semua <CopyButton text={codes.join('\n')} label="Salin kode cadangan" />
            </p>
        </Notice>
    );
}

const actions = {
    codes: {
        url: '/account/two-factor/recovery-codes',
        method: 'post',
        button: 'Buat kode cadangan baru',
    },
    off: { url: '/account/two-factor', method: 'delete', button: 'Matikan' },
} as const;

function Manage() {
    const [chosen, setChosen] = useState<keyof typeof actions | null>(null);

    if (!chosen) {
        return (
            <div className="flex flex-wrap gap-2">
                <Button type="button" variant="outline" onClick={() => setChosen('codes')}>
                    {actions.codes.button}
                </Button>
                <Button type="button" variant="ghost" className="text-destructive" onClick={() => setChosen('off')}>
                    {actions.off.button}
                </Button>
            </div>
        );
    }

    const { url, method, button } = actions[chosen];

    return (
        <Form
            key={chosen}
            action={url}
            method={method}
            noValidate
            resetOnError
            options={{ preserveScroll: true }}
            onSuccess={() => setChosen(null)}
            className="grid w-full max-w-xs justify-items-start gap-4"
        >
            {({ errors, processing }) => (
                <>
                    <TextField
                        label="Kode authenticator atau kode cadangan"
                        name="code"
                        id="two_factor_proof"
                        autoComplete="one-time-code"
                        autoFocus
                        error={errors.code}
                    />
                    <div className="flex items-center gap-2">
                        <SubmitButton
                            processing={processing}
                            size="default"
                            variant={chosen === 'off' ? 'destructive' : 'default'}
                        >
                            {button}
                        </SubmitButton>
                        <Button type="button" variant="ghost" onClick={() => setChosen(null)}>
                            Batal
                        </Button>
                    </div>
                </>
            )}
        </Form>
    );
}
