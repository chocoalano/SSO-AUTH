import { cn } from 'cn';
import { CircleCheck, CircleDashed, CircleX, Clock } from 'lucide-react';
import type { ReactNode } from 'react';

import { Badge } from '@/components/ui/badge';

const tones = {
    success: { icon: CircleCheck, color: 'text-emerald-600 dark:text-emerald-500' },
    warning: { icon: Clock, color: 'text-amber-600 dark:text-amber-500' },
    danger: { icon: CircleX, color: 'text-destructive' },
    neutral: { icon: CircleDashed, color: 'text-muted-foreground' },
};

export type Tone = keyof typeof tones;

/** shadcn's dashboard pattern: a quiet outline badge, with the state carried by its icon and words. */
export function StatusBadge({ tone, className, children }: { tone: Tone; className?: string; children: ReactNode }) {
    const { icon: Icon, color } = tones[tone];

    return (
        <Badge variant="outline" className={cn('bg-background text-muted-foreground', className)}>
            <Icon className={color} />
            {children}
        </Badge>
    );
}
