import { router } from '@inertiajs/react';
import { Fingerprint } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { FieldError } from '@/components/ui/field';
import { Spinner } from '@/components/ui/spinner';
import { signWithPasskey, usePasskeySupport } from '@/lib/passkey';

export function PasskeySignIn({ error }: { error?: string }) {
    const supported = usePasskeySupport();
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState('');

    if (!supported) {
        return null;
    }

    const signIn = async () => {
        setBusy(true);
        setFailure('');
        try {
            const options = await fetch('/login/passkey', { headers: { Accept: 'application/json' } });
            if (!options.ok) {
                throw new Error('refused');
            }
            const answer = await signWithPasskey(await options.json());
            router.post('/login/passkey', answer, { onFinish: () => setBusy(false) });
        } catch (cause) {
            setBusy(false);
            // Closing the browser's own dialog is not a failure worth reporting.
            if (!(cause instanceof DOMException && cause.name === 'NotAllowedError')) {
                setFailure('Passkey tidak bisa dipakai sekarang. Masuk dengan password.');
            }
        }
    };

    return (
        <div className="mt-5 grid gap-2">
            <Button type="button" variant="outline" size="lg" onClick={signIn} disabled={busy}>
                {busy ? <Spinner /> : <Fingerprint />}
                Masuk dengan passkey
            </Button>
            {(failure || error) && <FieldError>{failure || error}</FieldError>}
        </div>
    );
}
