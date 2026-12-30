import { cn } from 'cn';
import { useAppName } from '@/hooks/use-app-name';

/** The Garuda on its own, in the green made for the page's theme. */
export function Mark({ className }: { className?: string }) {
    return (
        <>
            <img
                src="/brand/garuda-mark-on-light.svg"
                alt=""
                className={cn('size-8 shrink-0 dark:hidden', className)}
            />
            <img
                src="/brand/garuda-mark-on-dark.svg"
                alt=""
                className={cn('hidden size-8 shrink-0 dark:block', className)}
            />
        </>
    );
}

/** The application's icon, which brings its own background. */
export function AppIcon({ className }: { className?: string }) {
    return <img src="/favicon.svg" alt="" className={cn('size-8 shrink-0', className)} />;
}

/** The brand's picture: the Garuda carrying the applications. */
export function Illustration({ className }: { className?: string }) {
    return (
        <img src="/brand/garuda-emerald.webp" width={768} height={768} alt="" loading="lazy" className={className} />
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
