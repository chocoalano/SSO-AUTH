import { router } from '@inertiajs/react';
import { KeyRound } from 'lucide-react';

import { AppTile } from '@/components/console/app-tile';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

/** The applications someone may open, by code. */
export type Access = Record<string, 'user' | 'admin'>;

const levels = { none: 'Tanpa akses', user: 'Pengguna', admin: 'Admin aplikasi' };

export function AccessSummary({
    email,
    access,
    applications,
    invited,
    onEdit,
}: {
    email: string;
    access: Access;
    applications: string[];
    invited: boolean;
    onEdit?: () => void;
}) {
    if (invited) {
        return <span className="text-sm text-muted-foreground">Setelah undangan diterima</span>;
    }

    if (applications.length === 0) {
        return <span className="text-sm text-muted-foreground">Belum ada aplikasi aktif</span>;
    }

    const held = applications.filter((code) => access[code]);

    return (
        <div className="flex flex-wrap items-center gap-1.5">
            {held.map((code) => (
                <Badge key={code} variant={access[code] === 'admin' ? 'default' : 'secondary'}>
                    {code}
                    {access[code] === 'admin' && ' · admin'}
                </Badge>
            ))}
            {held.length === 0 && <span className="text-sm text-muted-foreground">Tanpa akses</span>}
            {onEdit && (
                <Button variant="ghost" size="sm" onClick={onEdit} aria-label={`Atur akses ${email}`}>
                    <KeyRound /> Atur
                </Button>
            )}
        </div>
    );
}

/** Each choice is saved as it is made. */
export function AccessDialog({
    person,
    action,
    applications,
    onClose,
}: {
    person: { name: string; access: Access } | undefined;
    action: string;
    applications: string[];
    onClose: () => void;
}) {
    return (
        <Dialog open={person !== undefined} onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-h-[85svh] overflow-y-auto">
                <DialogHeader>
                    <DialogTitle>Akses aplikasi</DialogTitle>
                    <DialogDescription>
                        Aplikasi yang boleh dibuka {person?.name}. Admin aplikasi juga mengatur izin di dalam aplikasi
                        itu.
                    </DialogDescription>
                </DialogHeader>
                <ul className="grid gap-3">
                    {applications.map((code) => (
                        <li key={code} className="flex items-center gap-3">
                            <AppTile code={code} className="size-9" />
                            <span className="flex-1 font-medium">{code}</span>
                            <Select
                                value={person?.access[code] ?? 'none'}
                                onValueChange={(level) =>
                                    router.put(`${action}/${code.toLowerCase()}`, { level }, { preserveScroll: true })
                                }
                            >
                                <SelectTrigger aria-label={`Akses ${code}`} className="w-40">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {Object.entries(levels).map(([value, label]) => (
                                        <SelectItem key={value} value={value}>
                                            {label}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </li>
                    ))}
                </ul>
            </DialogContent>
        </Dialog>
    );
}
