import { Link } from '@inertiajs/react';
import { cn } from 'cn';
import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { Card, CardAction, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Progress } from '@/components/ui/progress';

interface Props {
    label: string;
    value: ReactNode;
    /** What the number means; a bare figure tells nobody anything. */
    hint: ReactNode;
    icon: LucideIcon;
    tone?: 'default' | 'warning' | 'danger';
    href?: string;
    /** A share of a whole, drawn as a meter under the figure. */
    meter?: number;
}

const tones = {
    default: 'text-muted-foreground',
    warning: 'text-amber-600 dark:text-amber-500',
    danger: 'text-destructive',
};

/** The section card of shadcn's dashboard: label, figure, then what it means. */
export function Stat({ label, value, hint, icon: Icon, tone = 'default', href, meter }: Props) {
    const card = (
        <Card
            className={cn(
                '@container/card h-full gap-3 bg-linear-to-t from-primary/5 to-card py-4 shadow-xs sm:py-5',
                href && 'transition hover:border-ring hover:shadow-md',
            )}
        >
            <CardHeader className="gap-1.5 px-4 sm:px-5">
                <CardDescription>{label}</CardDescription>
                <CardTitle className="text-xl font-semibold tracking-tight tabular-nums @[200px]/card:text-2xl @[240px]/card:text-3xl">
                    {value}
                </CardTitle>
                <CardAction className="hidden sm:block">
                    <span className="flex size-8 items-center justify-center rounded-lg border bg-background">
                        <Icon className={cn('size-4', tones[tone])} />
                    </span>
                </CardAction>
            </CardHeader>
            <CardFooter className="mt-auto flex-col items-start gap-2 px-4 text-sm text-muted-foreground sm:px-5">
                {meter !== undefined && <Progress value={meter} aria-label={label} className="h-1.5" />}
                <span>{hint}</span>
            </CardFooter>
        </Card>
    );

    return href ? (
        <Link href={href} className="block rounded-xl">
            {card}
        </Link>
    ) : (
        card
    );
}

export function Stats({ children }: { children: ReactNode }) {
    return (
        <div className="grid grid-cols-2 gap-3 sm:gap-4 xl:grid-cols-[repeat(auto-fit,minmax(13rem,1fr))]">
            {children}
        </div>
    );
}
