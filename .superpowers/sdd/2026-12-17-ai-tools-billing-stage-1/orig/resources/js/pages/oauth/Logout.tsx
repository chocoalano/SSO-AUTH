import { Form, Link } from '@inertiajs/react';

import { SubmitButton } from '@/components/fields';
import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    application: string | null;
    clientId: string | null;
    postLogoutRedirectUri: string | null;
    state: string | null;
}

export default function Logout({ application, clientId, postLogoutRedirectUri, state }: Props) {
    const appName = useAppName();
    return (
        <AuthLayout
            title={`Keluar dari ${appName}?`}
            subtitle={`${application ?? 'Sebuah aplikasi'} meminta Anda keluar. Semua aplikasi ${appName} akan ikut keluar.`}
        >
            <Form
                action="/oauth/logout"
                method="post"
                transform={(data) => ({
                    ...data,
                    client_id: clientId ?? '',
                    post_logout_redirect_uri: postLogoutRedirectUri ?? '',
                    state: state ?? '',
                })}
                className="grid gap-2"
            >
                {({ processing }) => (
                    <>
                        <SubmitButton processing={processing}>Ya, keluar</SubmitButton>
                        <Button asChild variant="outline" size="lg">
                            <Link href="/account">Batal</Link>
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}
