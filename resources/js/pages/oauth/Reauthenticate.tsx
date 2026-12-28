import { Form, Link } from '@inertiajs/react';

import { SubmitButton } from '@/components/fields';
import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    application: string;
    continueTo: string;
}

export default function Reauthenticate({ application, continueTo }: Props) {
    return (
        <AuthLayout
            title="Masuk sekali lagi"
            subtitle={`${application} meminta Anda membuktikan ulang bahwa ini Anda.`}
        >
            <Form
                action="/oauth/reauthentication"
                method="post"
                transform={(data) => ({ ...data, continue_to: continueTo })}
                className="grid gap-2"
            >
                {({ processing }) => (
                    <>
                        <SubmitButton processing={processing}>Masuk lagi</SubmitButton>
                        <Button asChild variant="outline" size="lg">
                            <Link href="/account">Batal</Link>
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}
