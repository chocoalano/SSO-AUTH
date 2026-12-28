import { cn } from 'cn';
import type { ReactNode } from 'react';

import { Notice } from '@/components/notice';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';

export type Network = 'google' | 'apple' | 'facebook' | 'instagram' | 'tiktok';

export interface Choice {
    key: Network;
    label: string;
    ready: boolean;
}

const icons: Record<Network, ReactNode> = {
    google: (
        <>
            <path
                fill="#4285F4"
                d="M22.6 12.3c0-.8-.1-1.5-.2-2.3H12v4.3h5.9a5 5 0 0 1-2.2 3.3v2.8h3.6c2.1-2 3.3-4.8 3.3-8.1Z"
            />
            <path
                fill="#34A853"
                d="M12 23c3 0 5.5-1 7.3-2.6l-3.6-2.8c-1 .7-2.2 1.1-3.7 1.1-2.9 0-5.3-1.9-6.2-4.5H2.1V17A11 11 0 0 0 12 23Z"
            />
            <path fill="#FBBC05" d="M5.8 14.2a6.6 6.6 0 0 1 0-4.3V7H2.1a11 11 0 0 0 0 9.9l3.7-2.8Z" />
            <path
                fill="#EA4335"
                d="M12 5.4c1.6 0 3 .6 4.2 1.6l3.2-3.2A11 11 0 0 0 2.1 7l3.7 2.9C6.7 7.3 9.1 5.4 12 5.4Z"
            />
        </>
    ),
    apple: (
        <path
            fill="currentColor"
            d="M16.4 12.7c0-2.4 2-3.6 2.1-3.7a4.5 4.5 0 0 0-3.5-1.9c-1.5-.2-2.9.9-3.6.9-.8 0-1.9-.9-3.1-.8-1.6 0-3.1.9-3.9 2.3-1.7 2.9-.4 7.2 1.2 9.6.8 1.2 1.7 2.5 3 2.4 1.2 0 1.7-.8 3.1-.8s1.9.8 3.2.8c1.3 0 2.1-1.2 2.9-2.3.9-1.4 1.3-2.7 1.3-2.7 0-.1-2.7-1-2.7-3.8ZM14.1 5.7c.6-.8 1.1-1.9 1-3-1 0-2.1.7-2.8 1.4-.6.7-1.2 1.8-1 2.9 1 .1 2.1-.5 2.8-1.3Z"
        />
    ),
    facebook: (
        <path
            fill="#1877F2"
            d="M24 12a12 12 0 1 0-13.9 11.9v-8.4H7.1V12h3V9.4c0-3 1.8-4.7 4.5-4.7 1.3 0 2.7.2 2.7.2v3h-1.5c-1.5 0-2 .9-2 1.9V12h3.3l-.5 3.5h-2.8v8.4A12 12 0 0 0 24 12Z"
        />
    ),
    instagram: (
        <g fill="none" stroke="#C13584" strokeWidth="2">
            <rect x="3" y="3" width="18" height="18" rx="5.5" />
            <circle cx="12" cy="12" r="4.2" />
            <circle cx="17.4" cy="6.6" r="0.6" fill="#C13584" />
        </g>
    ),
    tiktok: (
        <path
            fill="currentColor"
            d="M16.8 2h-3.4v13.6a2.9 2.9 0 1 1-2-2.8V9.3a6.4 6.4 0 1 0 5.4 6.3V8.7a8 8 0 0 0 4.6 1.5V6.8a4.7 4.7 0 0 1-4.6-4.8Z"
        />
    ),
};

export function NetworkIcon({ network }: { network: Network }) {
    return (
        <svg viewBox="0 0 24 24" aria-hidden="true" className="size-5 shrink-0">
            {icons[network]}
        </svg>
    );
}

export function SocialButtons({ providers, error }: { providers: Choice[]; error?: string }) {
    if (providers.length === 0) {
        return null;
    }

    const missing = providers.some((provider) => !provider.ready);

    return (
        <div className="mt-6">
            <div className="flex items-center gap-3 text-xs text-muted-foreground">
                <Separator className="flex-1" />
                atau lanjutkan dengan
                <Separator className="flex-1" />
            </div>

            {error && (
                <Notice tone="danger" className="mt-4">
                    {error}
                </Notice>
            )}

            <ul className="mt-4 grid grid-cols-2 gap-2">
                {providers.map((provider, index) => (
                    <li key={provider.key} className={cn(index === 0 && providers.length % 2 === 1 && 'col-span-2')}>
                        {/* A plain link: the browser has to leave for the provider's site. */}
                        <Button asChild variant="outline" size="lg" className="w-full">
                            <a
                                href={`/auth/${provider.key}/redirect`}
                                aria-label={`Lanjutkan dengan ${provider.label}`}
                            >
                                <NetworkIcon network={provider.key} />
                                {provider.label}
                                {!provider.ready && <Badge variant="secondary">Atur</Badge>}
                            </a>
                        </Button>
                    </li>
                ))}
            </ul>

            {missing && (
                <p className="mt-3 text-xs text-muted-foreground">
                    Tombol bertanda “Atur” belum punya kredensial. Klik untuk melihat cara mengisinya. Di production
                    tombol itu disembunyikan.
                </p>
            )}
        </div>
    );
}
