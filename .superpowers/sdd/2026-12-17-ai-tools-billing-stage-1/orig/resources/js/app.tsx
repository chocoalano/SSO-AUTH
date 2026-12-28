import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';

import { watchTheme } from '@/components/theme';

void createInertiaApp({
    serverHead: true,
    progress: {
        color: 'var(--primary)',
    },
});

if (typeof document !== 'undefined') {
    watchTheme();
}

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
