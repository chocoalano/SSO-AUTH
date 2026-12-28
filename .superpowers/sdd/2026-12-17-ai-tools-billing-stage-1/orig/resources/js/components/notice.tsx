import { cn } from 'cn';
import { CircleAlert, CircleCheck, Info, TriangleAlert } from 'lucide-react';
import type { ReactNode } from 'react';

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';

const tones = {
    info: { icon: Info, icons: '', role: 'status', variant: 'default' },
    success: {
        icon: CircleCheck,
        icons: '*:[svg]:text-emerald-600 dark:*:[svg]:text-emerald-500',
        role: 'status',
        variant: 'default',
    },
    warning: {
        icon: TriangleAlert,
        icons: '*:[svg]:text-amber-600 dark:*:[svg]:text-amber-500',
        role: 'status',
        variant: 'default',
    },
    danger: { icon: CircleAlert, icons: '', role: 'alert', variant: 'destructive' },
} as const;

interface Props {
    tone?: keyof typeof tones;
    title?: string;
    className?: string;
    children: ReactNode;
}

export function Notice({ tone = 'info', title, className, children }: Props) {
    const { icon: Icon, icons, role, variant } = tones[tone];

    return (
        <Alert role={role} variant={variant} className={cn(icons, className)}>
            <Icon />
            {title && <AlertTitle>{title}</AlertTitle>}
            <AlertDescription className={tone === 'danger' ? undefined : 'text-foreground'}>
                {children}
            </AlertDescription>
        </Alert>
    );
}
