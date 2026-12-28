import { cn } from 'cn';
import { useAppName } from '@/hooks/use-app-name';

/** Four tiles for many applications behind one door. */
export function Mark({ className }: { className?: string }) {
    return (
        <svg viewBox="0 0 24 24" aria-hidden="true" fill="currentColor" className={cn('size-7 shrink-0', className)}>
            <rect x="2" y="2" width="9" height="9" rx="2.5" />
            <rect x="13" y="2" width="9" height="9" rx="2.5" opacity="0.55" />
            <rect x="2" y="13" width="9" height="9" rx="2.5" opacity="0.55" />
            <rect x="13" y="13" width="9" height="9" rx="2.5" opacity="0.3" />
        </svg>
    );
}

export function Logo({ className }: { className?: string }) {
    const appName = useAppName();
    return (
        <span className={cn('inline-flex items-center gap-2 text-xl font-semibold tracking-tight', className)}>
            <Mark />
            {appName}
        </span>
    );
}
