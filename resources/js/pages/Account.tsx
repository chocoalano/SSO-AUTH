import { Link } from '@inertiajs/react';
import { useState } from 'react';

import { Applications, Organizations, Workspaces } from '@/components/account/access';
import type { Deletion } from '@/components/account/delete-account';
import { History } from '@/components/account/history';
import { Overview } from '@/components/account/overview';
import { Passkeys } from '@/components/account/passkeys';
import { Profile } from '@/components/account/profile';
import { SignInMethods } from '@/components/account/sign-in';
import { TwoFactorCard } from '@/components/account/two-factor';
import type { TwoFactor } from '@/components/account/two-factor';
import type {
    AccountUser,
    ConnectedApplication,
    Organization,
    Passkey,
    SecurityEvent,
    Workspace,
} from '@/components/account/types';
import { Notice } from '@/components/notice';
import type { Choice } from '@/components/social';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import ConsoleLayout from '@/layouts/ConsoleLayout';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    user: AccountUser;
    hasPassword: boolean;
    emailVerified: boolean;
    connections: (Choice & { connected: boolean })[];
    twoFactor: TwoFactor;
    applications: ConnectedApplication[];
    workspaces: Workspace[];
    organizations: Organization[];
    activity: SecurityEvent[];
    failedAttempts: number;
    passwordChangedAt: string | null;
    pendingEmail: string | null;
    deletion: Deletion;
    passkeys: Passkey[];
}

export default function Account({
    user,
    hasPassword,
    emailVerified,
    connections,
    twoFactor,
    applications,
    workspaces,
    organizations,
    activity,
    failedAttempts,
    passwordChangedAt,
    pendingEmail,
    deletion,
    passkeys,
}: Props) {
    const appName = useAppName();
    const [tab, setTab] = useState('keamanan');

    return (
        <ConsoleLayout title="Akun saya" subtitle={`Keamanan, profil, dan akses akun ${appName} Anda.`}>
            <div className="grid grid-cols-1 gap-4">
                {twoFactor.required && (
                    <Notice tone="warning">
                        Anda pemilik atau admin tenant. Aktifkan verifikasi dua langkah di tab Keamanan sebelum membuka
                        console tenant.
                    </Notice>
                )}
                {!emailVerified && (
                    <Notice tone="warning">
                        Email belum terverifikasi.{' '}
                        <Link href="/verify-email" className="font-medium underline underline-offset-4">
                            Verifikasi sekarang
                        </Link>
                    </Notice>
                )}

                {workspaces.length > 0 && <Workspaces workspaces={workspaces} />}

                <Overview
                    user={user}
                    hasPassword={hasPassword}
                    lastLogin={activity.find((event) => event.action === 'login')}
                />

                {failedAttempts > 0 && (
                    <Notice tone="warning" title={`${failedAttempts} percobaan masuk gagal dalam 30 hari terakhir`}>
                        Password atau kode yang salah dimasukkan untuk akun ini.{' '}
                        <Button
                            variant="link"
                            className="h-auto p-0 align-baseline text-foreground underline"
                            onClick={() => setTab('aktivitas')}
                        >
                            Lihat aktivitas
                        </Button>
                    </Notice>
                )}

                <Tabs value={tab} onValueChange={setTab} className="mt-2 gap-4">
                    <TabsList className="w-full sm:w-fit">
                        <TabsTrigger value="keamanan" className="sm:px-4">
                            Keamanan
                        </TabsTrigger>
                        <TabsTrigger value="profil" className="sm:px-4">
                            Profil
                        </TabsTrigger>
                        <TabsTrigger value="akses" className="sm:px-4">
                            Akses
                        </TabsTrigger>
                        <TabsTrigger value="aktivitas" className="sm:px-4">
                            Aktivitas
                        </TabsTrigger>
                    </TabsList>

                    <TabsContent value="keamanan" className="grid items-start gap-4 @4xl/main:grid-cols-2">
                        <SignInMethods
                            hasPassword={hasPassword}
                            passwordChangedAt={passwordChangedAt}
                            connections={connections}
                        />
                        <TwoFactorCard
                            twoFactor={twoFactor}
                            since={user.two_factor_confirmed_at}
                            hasPassword={hasPassword}
                            emailVerified={emailVerified}
                        />
                        <Passkeys passkeys={passkeys} hasPassword={hasPassword} emailVerified={emailVerified} />
                    </TabsContent>
                    <TabsContent value="profil">
                        <Profile
                            user={user}
                            pendingEmail={pendingEmail}
                            hasPassword={hasPassword}
                            emailVerified={emailVerified}
                            deletion={deletion}
                        />
                    </TabsContent>
                    <TabsContent value="akses" className="grid items-start gap-4 @4xl/main:grid-cols-2">
                        <Applications applications={applications} />
                        <Organizations organizations={organizations} verified={emailVerified} />
                    </TabsContent>
                    <TabsContent value="aktivitas">
                        <History activity={activity} />
                    </TabsContent>
                </Tabs>
            </div>
        </ConsoleLayout>
    );
}
