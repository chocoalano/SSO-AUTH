import { router } from '@inertiajs/react';
import {
    Building2,
    CreditCard,
    Grid2x2,
    History,
    KeyRound,
    LayoutDashboard,
    Network,
    ShieldCheck,
    UserRound,
    Users,
} from 'lucide-react';
import { useEffect, useState } from 'react';

import {
    Command,
    CommandDialog,
    CommandEmpty,
    CommandGroup,
    CommandInput,
    CommandItem,
    CommandList,
    CommandSeparator,
} from '@/components/ui/command';

interface Results {
    users: { id: number; name: string; email: string }[];
    tenants: { name: string; slug: string }[];
    clients: { id: number; name: string; clientId: string }[];
}

const empty: Results = { users: [], tenants: [], clients: [] };

export const pages = [
    { href: '/superadmin', label: 'Ringkasan', icon: LayoutDashboard },
    { href: '/superadmin/users', label: 'Pengguna', icon: Users },
    { href: '/superadmin/tenants', label: 'Tenant', icon: Building2 },
    { href: '/superadmin/applications', label: 'Katalog aplikasi', icon: Grid2x2 },
    { href: '/superadmin/clients', label: 'Klien SSO', icon: Network },
    { href: '/superadmin/panda-licenses', label: 'Panda Panel Key', icon: KeyRound },
    { href: '/superadmin/billing', label: 'Tagihan', icon: CreditCard },
    { href: '/superadmin/security', label: 'Keamanan', icon: ShieldCheck },
    { href: '/superadmin/audit', label: 'Jejak audit', icon: History },
];

/** ⌘K: jump to a page, or find a person, tenant or application by what they are called. */
export function SearchPalette({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const [query, setQuery] = useState('');
    const [found, setFound] = useState<Results>(empty);
    const term = query.trim();

    useEffect(() => {
        if (term.length < 2) {
            return;
        }

        const control = new AbortController();
        const timer = setTimeout(() => {
            fetch(`/superadmin/search?q=${encodeURIComponent(term)}`, {
                headers: { Accept: 'application/json' },
                signal: control.signal,
            })
                .then((response) => (response.ok ? (response.json() as Promise<Results>) : empty))
                .then(setFound)
                .catch(() => undefined);
        }, 200);

        return () => {
            clearTimeout(timer);
            control.abort();
        };
    }, [term]);

    const results = term.length < 2 ? empty : found;
    const go = (href: string) => {
        onOpenChange(false);
        setQuery('');
        router.visit(href);
    };
    const matching = pages.filter((page) => page.label.toLowerCase().includes(term.toLowerCase()));
    const any = results.users.length + results.tenants.length + results.clients.length + matching.length > 0;

    return (
        <CommandDialog
            open={open}
            onOpenChange={onOpenChange}
            title="Cari di panel"
            description="Ketik nama, email, slug tenant, atau halaman."
        >
            <Command shouldFilter={false}>
                <CommandInput
                    value={query}
                    onValueChange={setQuery}
                    placeholder="Cari orang, tenant, aplikasi, halaman…"
                />
                <CommandList>
                    {!any && <CommandEmpty>Tidak ada yang cocok.</CommandEmpty>}
                    {matching.length > 0 && (
                        <CommandGroup heading="Halaman">
                            {matching.map((page) => (
                                <CommandItem key={page.href} value={page.href} onSelect={() => go(page.href)}>
                                    <page.icon /> {page.label}
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    )}
                    {results.users.length > 0 && (
                        <>
                            <CommandSeparator />
                            <CommandGroup heading="Pengguna">
                                {results.users.map((user) => (
                                    <CommandItem
                                        key={user.id}
                                        value={`user-${user.id}`}
                                        onSelect={() => go(`/superadmin/users/${user.id}`)}
                                    >
                                        <UserRound />
                                        <span className="truncate">{user.name}</span>
                                        <span className="ml-auto truncate text-xs text-muted-foreground">
                                            {user.email}
                                        </span>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        </>
                    )}
                    {results.tenants.length > 0 && (
                        <>
                            <CommandSeparator />
                            <CommandGroup heading="Tenant">
                                {results.tenants.map((tenant) => (
                                    <CommandItem
                                        key={tenant.slug}
                                        value={`tenant-${tenant.slug}`}
                                        onSelect={() => go(`/superadmin/tenants/${tenant.slug}`)}
                                    >
                                        <Building2 />
                                        <span className="truncate">{tenant.name}</span>
                                        <span className="ml-auto text-xs text-muted-foreground">{tenant.slug}</span>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        </>
                    )}
                    {results.clients.length > 0 && (
                        <>
                            <CommandSeparator />
                            <CommandGroup heading="Klien SSO">
                                {results.clients.map((client) => (
                                    <CommandItem
                                        key={client.id}
                                        value={`client-${client.id}`}
                                        onSelect={() => go(`/superadmin/clients/${client.id}`)}
                                    >
                                        <Network />
                                        <span className="truncate">{client.name}</span>
                                        <span className="ml-auto truncate font-mono text-xs text-muted-foreground">
                                            {client.clientId}
                                        </span>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        </>
                    )}
                </CommandList>
            </Command>
        </CommandDialog>
    );
}
