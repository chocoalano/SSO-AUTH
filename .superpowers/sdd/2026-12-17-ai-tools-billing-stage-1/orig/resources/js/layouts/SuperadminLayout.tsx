import { Head, Link, usePage } from '@inertiajs/react';
import {
    Building2,
    ChevronsUpDown,
    CircleUserRound,
    CreditCard,
    Grid2x2,
    History,
    LayoutDashboard,
    LogOut,
    Network,
    PackageOpen,
    Search,
    ShieldCheck,
    Users,
} from 'lucide-react';
import type { CSSProperties, ReactNode } from 'react';
import { useEffect, useState } from 'react';

import { Mark } from '@/components/brand';
import { initials } from '@/components/console/person';
import { Notice } from '@/components/notice';
import { SearchPalette } from '@/components/superadmin/search';
import type { Admin } from '@/components/superadmin/types';
import { StatusBadge } from '@/components/status-badge';
import { ThemeToggle } from '@/components/theme';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from '@/components/ui/breadcrumb';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Kbd, KbdGroup } from '@/components/ui/kbd';
import { Separator } from '@/components/ui/separator';
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarInset,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarProvider,
    SidebarRail,
    SidebarTrigger,
} from '@/components/ui/sidebar';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { useAppName } from '@/hooks/use-app-name';

const sections = [
    {
        label: 'Platform',
        pages: [
            { path: '', label: 'Ringkasan', icon: LayoutDashboard },
            { path: '/users', label: 'Pengguna', icon: Users },
            { path: '/tenants', label: 'Tenant', icon: Building2 },
        ],
    },
    {
        label: 'Integrasi',
        pages: [
            { path: '/applications', label: 'Katalog aplikasi', icon: Grid2x2 },
            { path: '/clients', label: 'Klien SSO', icon: Network },
            { path: '/package', label: 'Paket sso-sas', icon: PackageOpen },
        ],
    },
    {
        label: 'Kendali',
        pages: [
            { path: '/billing', label: 'Tagihan', icon: CreditCard },
            { path: '/security', label: 'Keamanan', icon: ShieldCheck },
            { path: '/audit', label: 'Jejak audit', icon: History },
        ],
    },
];

const root = '/superadmin';

interface Props {
    title: string;
    subtitle?: string;
    /** The list this page belongs under, for the breadcrumb. */
    parent?: { label: string; href: string };
    actions?: ReactNode;
    children: ReactNode;
}

export default function SuperadminLayout({ title, subtitle, parent, actions, children }: Props) {
    const appName = useAppName();
    const { props, url } = usePage<{ admin: Admin; status?: string | null; errors: Record<string, string> }>();
    const { admin } = props;
    const current = url.split('?')[0]!;
    const [searching, setSearching] = useState(false);
    // The pages show their own errors in the dialog that sent the change; these two have no dialog.
    const problem = props.errors.notice ? undefined : (props.errors.user ?? props.errors.tenant ?? props.errors.client);

    useEffect(() => {
        const open = (event: KeyboardEvent) => {
            if (event.key.toLowerCase() === 'k' && (event.metaKey || event.ctrlKey)) {
                event.preventDefault();
                setSearching((value) => !value);
            }
        };
        document.addEventListener('keydown', open);

        return () => document.removeEventListener('keydown', open);
    }, []);

    return (
        <TooltipProvider>
            <SidebarProvider
                style={
                    {
                        '--sidebar-width': 'calc(var(--spacing) * 72)',
                        '--header-height': 'calc(var(--spacing) * 12)',
                    } as CSSProperties
                }
            >
                <Head title={`${title} · Superadmin ${appName}`} />

                <Sidebar variant="inset" collapsible="icon">
                    <SidebarHeader>
                        <SidebarMenu>
                            <SidebarMenuItem>
                                <SidebarMenuButton size="lg" asChild>
                                    <Link href={root}>
                                        <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                                            <Mark className="size-5" />
                                        </span>
                                        <span className="grid min-w-0 flex-1 text-left leading-tight">
                                            <span className="truncate font-semibold">{appName}</span>
                                            <span className="truncate text-xs">Panel superadmin</span>
                                        </span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarHeader>

                    <SidebarContent>
                        <nav aria-label="Panel superadmin">
                            {sections.map((section) => (
                                <SidebarGroup key={section.label}>
                                    <SidebarGroupLabel>{section.label}</SidebarGroupLabel>
                                    <SidebarGroupContent>
                                        <SidebarMenu>
                                            {section.pages.map((page) => {
                                                const href = `${root}${page.path}`;
                                                const active =
                                                    current === href ||
                                                    (page.path !== '' && current.startsWith(`${href}/`));

                                                return (
                                                    <SidebarMenuItem key={page.label}>
                                                        <SidebarMenuButton
                                                            asChild
                                                            isActive={active}
                                                            tooltip={page.label}
                                                        >
                                                            <Link
                                                                href={href}
                                                                aria-current={active ? 'page' : undefined}
                                                            >
                                                                <page.icon />
                                                                <span>{page.label}</span>
                                                            </Link>
                                                        </SidebarMenuButton>
                                                    </SidebarMenuItem>
                                                );
                                            })}
                                        </SidebarMenu>
                                    </SidebarGroupContent>
                                </SidebarGroup>
                            ))}
                        </nav>

                        <SidebarGroup className="mt-auto">
                            <SidebarGroupContent>
                                <SidebarMenu>
                                    <SidebarMenuItem>
                                        <SidebarMenuButton asChild tooltip="Kembali ke Console">
                                            <Link href="/tenants">
                                                <Building2 />
                                                <span>Kembali ke Console</span>
                                            </Link>
                                        </SidebarMenuButton>
                                    </SidebarMenuItem>
                                </SidebarMenu>
                            </SidebarGroupContent>
                        </SidebarGroup>
                    </SidebarContent>

                    <SidebarFooter>
                        <SidebarMenu>
                            <SidebarMenuItem>
                                <DropdownMenu>
                                    <DropdownMenuTrigger asChild>
                                        <SidebarMenuButton size="lg" aria-label="Menu akun">
                                            <Avatar className="rounded-lg after:rounded-lg">
                                                <AvatarFallback className="rounded-lg font-semibold">
                                                    {initials(admin.user.name)}
                                                </AvatarFallback>
                                            </Avatar>
                                            <span className="grid min-w-0 flex-1 text-left leading-tight">
                                                <span className="truncate font-medium">{admin.user.name}</span>
                                                <span className="truncate text-xs">{admin.user.email}</span>
                                            </span>
                                            <ChevronsUpDown className="ml-auto" />
                                        </SidebarMenuButton>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent side="top" align="start" className="w-56">
                                        <DropdownMenuItem asChild>
                                            <Link href="/account">
                                                <CircleUserRound /> Akun
                                            </Link>
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem asChild>
                                            <Link href="/logout" method="post" as="button" className="w-full">
                                                <LogOut /> Keluar
                                            </Link>
                                        </DropdownMenuItem>
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarFooter>
                    <SidebarRail />
                </Sidebar>

                <SidebarInset className="min-w-0">
                    <header className="sticky top-0 z-10 flex h-(--header-height) shrink-0 items-center gap-2 rounded-t-xl border-b bg-background/90 px-4 backdrop-blur lg:px-6">
                        <SidebarTrigger aria-label="Buka atau tutup menu" className="-ml-1" />
                        <Separator orientation="vertical" className="mx-2 h-4! self-center!" />
                        <Breadcrumb>
                            <BreadcrumbList>
                                <BreadcrumbItem className="hidden sm:block">
                                    <BreadcrumbLink asChild>
                                        <Link href={root}>Superadmin</Link>
                                    </BreadcrumbLink>
                                </BreadcrumbItem>
                                {parent && (
                                    <>
                                        <BreadcrumbSeparator className="hidden sm:block" />
                                        <BreadcrumbItem className="hidden sm:block">
                                            <BreadcrumbLink asChild>
                                                <Link href={parent.href}>{parent.label}</Link>
                                            </BreadcrumbLink>
                                        </BreadcrumbItem>
                                    </>
                                )}
                                <BreadcrumbSeparator className="hidden sm:block" />
                                <BreadcrumbItem className="min-w-0">
                                    <BreadcrumbPage className="truncate">{title}</BreadcrumbPage>
                                </BreadcrumbItem>
                            </BreadcrumbList>
                        </Breadcrumb>
                        <div className="ml-auto flex items-center gap-2">
                            <Button
                                variant="outline"
                                size="sm"
                                onClick={() => setSearching(true)}
                                aria-label="Cari di panel"
                                className="text-muted-foreground"
                            >
                                <Search />
                                <span className="hidden sm:inline">Cari…</span>
                                <KbdGroup className="hidden sm:inline-flex">
                                    <Kbd>⌘</Kbd>
                                    <Kbd>K</Kbd>
                                </KbdGroup>
                            </Button>
                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <span tabIndex={0} className="hidden rounded-md sm:inline-flex">
                                        <StatusBadge tone={admin.confirmed ? 'success' : 'neutral'}>
                                            {admin.confirmed ? 'Perubahan terbuka' : 'Perlu kode'}
                                        </StatusBadge>
                                    </span>
                                </TooltipTrigger>
                                <TooltipContent className="max-w-64">
                                    {admin.confirmed
                                        ? 'Anda baru memasukkan kode. Perubahan diterima tanpa kode selama 15 menit.'
                                        : 'Setiap perubahan meminta alasan dan kode authenticator sekali, lalu terbuka 15 menit.'}
                                </TooltipContent>
                            </Tooltip>
                            <ThemeToggle />
                        </div>
                    </header>

                    <div className="@container/main w-full px-4 py-4 md:py-6 lg:px-6">
                        <div className="flex flex-wrap items-end justify-between gap-4">
                            <div className="min-w-0">
                                <h1 className="text-2xl font-semibold tracking-tight break-words">{title}</h1>
                                {subtitle && <p className="mt-1 text-sm text-muted-foreground">{subtitle}</p>}
                            </div>
                            {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
                        </div>

                        {props.status && (
                            <Notice tone="success" className="mt-5">
                                {props.status}
                            </Notice>
                        )}
                        {problem && (
                            <Notice tone="danger" className="mt-5">
                                {problem}
                            </Notice>
                        )}

                        <div className="mt-6">{children}</div>
                    </div>
                </SidebarInset>

                <SearchPalette open={searching} onOpenChange={setSearching} />
            </SidebarProvider>
        </TooltipProvider>
    );
}
