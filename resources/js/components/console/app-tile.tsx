import { cn } from 'cn';
import {
    Boxes,
    Factory,
    Handshake,
    Landmark,
    Laptop,
    LayoutGrid,
    ScanBarcode,
    UsersRound,
    Warehouse,
    Wrench,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

const icons: Record<string, LucideIcon> = {
    HRMS: UsersRound,
    FATMS: Landmark,
    GAMS: Boxes,
    ITMS: Laptop,
    MTCMS: Wrench,
    ERP: Factory,
    INVMS: Warehouse,
    CRM: Handshake,
    POS: ScanBarcode,
};

export function AppTile({ code, className }: { code: string; className?: string }) {
    const Icon = icons[code] ?? LayoutGrid;

    return (
        <span
            aria-hidden
            className={cn(
                'flex size-10 shrink-0 items-center justify-center rounded-lg border bg-muted text-foreground',
                className,
            )}
        >
            <Icon className="size-5" />
        </span>
    );
}
