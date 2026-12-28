import { usePage } from '@inertiajs/react';

/** `APP_NAME`. Empty only on an error page that couldn't resolve the shared props. */
export function useAppName(): string {
    return usePage<{ appName?: string }>().props.appName ?? '';
}
