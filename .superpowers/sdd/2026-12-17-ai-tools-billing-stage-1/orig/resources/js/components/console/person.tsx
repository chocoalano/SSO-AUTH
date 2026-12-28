import { cn } from 'cn';

import { Avatar, AvatarFallback } from '@/components/ui/avatar';

export const initials = (name: string) =>
    name
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => word.charAt(0).toUpperCase())
        .join('');

export function Person({ name, className }: { name: string; className?: string }) {
    return (
        <Avatar className={cn('size-9', className)}>
            <AvatarFallback className="text-xs font-medium">{initials(name)}</AvatarFallback>
        </Avatar>
    );
}
