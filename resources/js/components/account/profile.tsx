import { Form } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { DeleteAccount } from '@/components/account/delete-account';
import type { Deletion } from '@/components/account/delete-account';
import { EmailCard } from '@/components/account/email';
import type { AccountUser } from '@/components/account/types';
import { CopyButton } from '@/components/console/copy-button';
import { longDay } from '@/components/console/time';
import { SubmitButton, TextField } from '@/components/fields';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    user: AccountUser;
    pendingEmail: string | null;
    hasPassword: boolean;
    emailVerified: boolean;
    deletion: Deletion;
}

export function Profile({ user, pendingEmail, hasPassword, emailVerified, deletion }: Props) {
    const appName = useAppName();
    return (
        <div className="grid items-start gap-4 @4xl/main:grid-cols-2">
            <Card>
                <CardHeader>
                    <CardTitle>Nama</CardTitle>
                    <CardDescription>Terlihat oleh rekan di organisasi Anda.</CardDescription>
                </CardHeader>
                <Form action="/account" method="put" noValidate className="grid gap-6">
                    {({ errors, processing }) => (
                        <>
                            <CardContent className="max-w-md">
                                <TextField
                                    label="Nama lengkap"
                                    name="name"
                                    defaultValue={user.name}
                                    autoComplete="name"
                                    error={errors.name}
                                />
                            </CardContent>
                            <CardFooter className="justify-end border-t pt-6">
                                <SubmitButton processing={processing} size="default">
                                    Simpan nama
                                </SubmitButton>
                            </CardFooter>
                        </>
                    )}
                </Form>
            </Card>

            <EmailCard
                email={user.email}
                pendingEmail={pendingEmail}
                hasPassword={hasPassword}
                emailVerified={emailVerified}
            />

            <Card>
                <CardHeader>
                    <CardTitle>Data akun</CardTitle>
                    <CardDescription>Dicatat oleh {appName} dan tidak bisa diubah dari halaman ini.</CardDescription>
                </CardHeader>
                <CardContent>
                    <dl className="divide-y text-sm">
                        <Detail
                            term="ID akun"
                            hint={`Pengenal yang diterima aplikasi saat Anda masuk lewat ${appName}.`}
                        >
                            <code className="font-mono text-xs break-all">{user.public_id}</code>
                            <CopyButton text={user.public_id} label="Salin ID akun" />
                        </Detail>
                        <Detail term="Dibuat">{longDay(user.created_at)}</Detail>
                    </dl>
                </CardContent>
            </Card>

            <DeleteAccount deletion={deletion} hasPassword={hasPassword} />
        </div>
    );
}

function Detail({ term, hint, children }: { term: string; hint?: string; children: ReactNode }) {
    return (
        <div className="grid gap-1 py-3 first:pt-0 last:pb-0 sm:grid-cols-[12rem_1fr] sm:gap-4">
            <dt className="text-muted-foreground">{term}</dt>
            <dd className="min-w-0">
                <span className="flex flex-wrap items-center gap-2 break-all">{children}</span>
                {hint && <span className="mt-1 block text-muted-foreground">{hint}</span>}
            </dd>
        </div>
    );
}
