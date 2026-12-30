import { Head, Link, usePage, usePoll } from '@inertiajs/react';
import {
    Building2,
    Check,
    ChevronsUpDown,
    CircleUserRound,
    Grid2x2,
    History,
    House,
    KeyRound,
    LayoutDashboard,
    LogOut,
    Plus,
    Receipt,
    ShieldCheck,
    UserPlus,
    Users,
} from 'lucide-react';
import type { CSSProperties, ReactNode } from 'react';
import { useEffect } from 'react';

import { AppIcon } from '@/components/brand';
import type { ConsoleShell } from '@/components/console/types';
import { initials } from '@/components/console/person';
import { roleLabels, tenantStatusLabels } from '@/components/console/types';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { ThemeToggle } from '@/components/theme';
import { Button } from '@/components/ui/button';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from '@/components/ui/breadcrumb';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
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
    SidebarMenuBadge,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarProvider,
    SidebarRail,
    SidebarTrigger,
} from '@/components/ui/sidebar';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useAppName } from '@/hooks/use-app-name';

const sections = [
    {
        label: 'Platform',
        pages: [
            { path: '', label: 'Ringkasan', icon: LayoutDashboard },
            { path: '/apps', label: 'Aplikasi', icon: Grid2x2 },
        ],
    },
    {
        label: 'Organisasi',
        pages: [
            { path: '/companies', label: 'Perusahaan', icon: Building2 },
            { path: '/members', label: 'Anggota', icon: Users },
        ],
    },
    {
        label: 'Administrasi',
        managersOnly: true,
        pages: [
            { path: '/billing', label: 'Tagihan', icon: Receipt },
            { path: '/audit', label: 'Jejak audit', icon: History },
        ],
    },
];

interface Props {
    title: string;
    subtitle?: string;
    /** The page this one belongs to, when it isn't the start of the console. */
    parent?: { label: string; href: string };
    actions?: ReactNode;
    /** Something on the page is still being prepared, so keep refreshing it. */
    busy?: boolean;
    children: ReactNode;
}

export default function ConsoleLayout({ title, subtitle, parent, actions, busy = false, children }: Props) {
    const appName = useAppName();
    const { props, url } = usePage<{
        console: ConsoleShell;
        status?: string | null;
        errors: Record<string, string>;
    }>();
    const { tenant, canManage } = props.console;
    const root = tenant ? `/t/${tenant.slug}` : '';
    const current = url.split('?')[0];
    const { errors } = props;
    const problem =
        errors.application ?? errors.member ?? errors.tenant ?? errors.billing ?? errors.order ?? errors.refund;
    const preparing = tenant?.status === 'requested' || tenant?.status === 'provisioning';
    const { start, stop } = usePoll(3000, {}, { autoStart: false });

    useEffect(() => {
        if (preparing || busy) {
            start();
        }

        return stop;
    }, [preparing, busy, start, stop]);

    return (
        <TooltipProvider>
            <SidebarProvider
                // The proportions of shadcn's dashboard-01.
                style={
                    {
                        '--sidebar-width': 'calc(var(--spacing) * 72)',
                        '--header-height': 'calc(var(--spacing) * 12)',
                    } as CSSProperties
                }
            >
                <Head title={`${title} · ${appName} Console`} />

                <Sidebar variant="inset" collapsible="icon">
                    <SidebarHeader>
                        <TenantSwitcher />
                    </SidebarHeader>

                    <SidebarContent>
                        {tenant && canManage && <QuickActions root={root} />}
                        {tenant && (
                            <nav aria-label="Tenant">
                                {sections
                                    .filter((section) => canManage || !section.managersOnly)
                                    .map((section) => (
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
                                                                {page.path === '/billing' &&
                                                                    props.console.billingDue && (
                                                                        <SidebarMenuBadge>
                                                                            <span className="size-2 rounded-full bg-amber-500" />
                                                                            <span className="sr-only">
                                                                                Perlu perhatian
                                                                            </span>
                                                                        </SidebarMenuBadge>
                                                                    )}
                                                            </SidebarMenuItem>
                                                        );
                                                    })}
                                                </SidebarMenu>
                                            </SidebarGroupContent>
                                        </SidebarGroup>
                                    ))}
                            </nav>
                        )}

                        {!tenant && (
                            <SidebarGroup>
                                <SidebarGroupLabel>Console</SidebarGroupLabel>
                                <SidebarMenu>
                                    <SidebarMenuItem>
                                        <SidebarMenuButton
                                            asChild
                                            isActive={current === '/tenants'}
                                            tooltip="Semua tenant"
                                        >
                                            <Link href="/tenants">
                                                <LayoutDashboard />
                                                <span>Semua tenant</span>
                                            </Link>
                                        </SidebarMenuButton>
                                    </SidebarMenuItem>
                                    <SidebarMenuItem>
                                        <SidebarMenuButton
                                            asChild
                                            isActive={current.startsWith('/panda-panel')}
                                            tooltip="Panda Panel"
                                        >
                                            <Link href="/panda-panel">
                                                <KeyRound />
                                                <span>Panda Panel</span>
                                            </Link>
                                        </SidebarMenuButton>
                                    </SidebarMenuItem>
                                </SidebarMenu>
                            </SidebarGroup>
                        )}

                        <SidebarGroup className="mt-auto">
                            <SidebarGroupContent>
                                <SidebarMenu>
                                    <SidebarMenuItem>
                                        <SidebarMenuButton
                                            asChild
                                            isActive={current === '/account'}
                                            tooltip="Akun saya"
                                        >
                                            <Link
                                                href="/account"
                                                aria-current={current === '/account' ? 'page' : undefined}
                                            >
                                                <CircleUserRound />
                                                <span>Akun saya</span>
                                            </Link>
                                        </SidebarMenuButton>
                                    </SidebarMenuItem>
                                    {props.console.superadmin && (
                                        <SidebarMenuItem>
                                            <SidebarMenuButton asChild tooltip="Panel superadmin">
                                                <Link href="/superadmin">
                                                    <ShieldCheck />
                                                    <span>Panel superadmin</span>
                                                </Link>
                                            </SidebarMenuButton>
                                        </SidebarMenuItem>
                                    )}
                                    <SidebarMenuItem>
                                        <SidebarMenuButton asChild tooltip="Halaman depan">
                                            <Link href="/">
                                                <House />
                                                <span>Halaman depan</span>
                                            </Link>
                                        </SidebarMenuButton>
                                    </SidebarMenuItem>
                                </SidebarMenu>
                            </SidebarGroupContent>
                        </SidebarGroup>
                    </SidebarContent>

                    <SidebarFooter>
                        <UserMenu />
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
                                        <Link href={tenant ? root : '/tenants'}>
                                            {tenant ? tenant.name : 'Console'}
                                        </Link>
                                    </BreadcrumbLink>
                                </BreadcrumbItem>
                                <BreadcrumbSeparator className="hidden sm:block" />
                                {parent && (
                                    <>
                                        <BreadcrumbItem>
                                            <BreadcrumbLink asChild>
                                                <Link href={parent.href}>{parent.label}</Link>
                                            </BreadcrumbLink>
                                        </BreadcrumbItem>
                                        <BreadcrumbSeparator />
                                    </>
                                )}
                                <BreadcrumbItem>
                                    <BreadcrumbPage>{tenant && current === root ? 'Ringkasan' : title}</BreadcrumbPage>
                                </BreadcrumbItem>
                            </BreadcrumbList>
                        </Breadcrumb>
                        <div className="ml-auto flex items-center gap-2">
                            {tenant && (
                                <StatusBadge
                                    tone={
                                        tenant.status === 'active'
                                            ? 'success'
                                            : tenant.status === 'failed'
                                              ? 'danger'
                                              : 'warning'
                                    }
                                >
                                    <span className="hidden sm:inline">Database</span>{' '}
                                    {tenantStatusLabels[tenant.status]}
                                </StatusBadge>
                            )}
                            <ThemeToggle />
                        </div>
                    </header>

                    <div className="@container/main w-full px-4 py-4 md:py-6 lg:px-6">
                        <div className="flex flex-wrap items-end justify-between gap-4">
                            <div>
                                <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                                {subtitle && <p className="mt-1 text-sm text-muted-foreground">{subtitle}</p>}
                            </div>
                            {actions}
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

                        {tenant && tenant.status !== 'active' && (
                            <Notice tone={tenant.status === 'failed' ? 'danger' : 'warning'} className="mt-5">
                                <p>
                                    {tenant.status === 'failed'
                                        ? (tenant.error ?? 'Database tenant gagal disiapkan.')
                                        : `Database tenant sedang disiapkan${tenant.step ? `: ${tenant.step}` : ''}. Halaman ini memperbarui sendiri.`}
                                </p>
                                {canManage && (
                                    <Button asChild variant="link" className="h-auto p-0 text-current underline">
                                        <Link href={`${root}/provisioning`} method="post" as="button" preserveScroll>
                                            {tenant.status === 'failed' ? 'Coba lagi' : 'Jalankan ulang'}
                                        </Link>
                                    </Button>
                                )}
                            </Notice>
                        )}

                        {props.console.billingDue && current !== root && !current.startsWith(`${root}/billing`) && (
                            <Notice tone="warning" className="mt-5">
                                <p>
                                    Ada langganan yang segera atau sudah berakhir.{' '}
                                    <Link href={`${root}/billing`} className="font-medium underline underline-offset-4">
                                        Buka Tagihan
                                    </Link>
                                </p>
                            </Notice>
                        )}

                        <div className="mt-6">{children}</div>
                    </div>
                </SidebarInset>
            </SidebarProvider>
        </TooltipProvider>
    );
}

/** The dashboard's "quick create": the two things a manager adds most. */
function QuickActions({ root }: { root: string }) {
    return (
        <SidebarGroup>
            <SidebarMenu>
                <SidebarMenuItem className="flex items-center gap-2">
                    <SidebarMenuButton
                        asChild
                        tooltip="Tambah aplikasi"
                        className="bg-primary text-primary-foreground hover:bg-primary/90 hover:text-primary-foreground active:bg-primary/90 active:text-primary-foreground"
                    >
                        <Link href={`${root}/apps`}>
                            <Plus />
                            <span>Tambah aplikasi</span>
                        </Link>
                    </SidebarMenuButton>
                    <Button
                        asChild
                        variant="outline"
                        size="icon"
                        className="size-8 shrink-0 group-data-[collapsible=icon]:hidden"
                    >
                        <Link href={`${root}/members`} aria-label="Ke daftar anggota">
                            <UserPlus />
                        </Link>
                    </Button>
                </SidebarMenuItem>
            </SidebarMenu>
        </SidebarGroup>
    );
}

function TenantSwitcher() {
    const appName = useAppName();
    const { tenant, tenants } = usePage<{ console: ConsoleShell }>().props.console;

    return (
        <SidebarMenu>
            <SidebarMenuItem>
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <SidebarMenuButton size="lg" aria-label="Pilih tenant">
                            <AppIcon />
                            <span className="grid min-w-0 flex-1 text-left leading-tight">
                                <span className="truncate font-semibold">
                                    {tenant ? tenant.name : `${appName} Console`}
                                </span>
                                <span className="truncate text-xs">
                                    {tenant ? roleLabels[tenant.role] : 'Pilih tenant'}
                                </span>
                            </span>
                            <ChevronsUpDown className="ml-auto" />
                        </SidebarMenuButton>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start" className="w-64">
                        <DropdownMenuLabel>Tenant Anda</DropdownMenuLabel>
                        {tenants.map((item) => (
                            <DropdownMenuItem key={item.slug} asChild>
                                <Link href={`/t/${item.slug}`}>
                                    <Check className={item.slug === tenant?.slug ? '' : 'invisible'} />
                                    <span className="flex-1 truncate">{item.name}</span>
                                    <span className="text-xs text-muted-foreground">{roleLabels[item.role]}</span>
                                </Link>
                            </DropdownMenuItem>
                        ))}
                        <DropdownMenuSeparator />
                        <DropdownMenuItem asChild>
                            <Link href="/tenants">
                                <Plus /> Semua tenant & buat baru
                            </Link>
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            </SidebarMenuItem>
        </SidebarMenu>
    );
}

function UserMenu() {
    const { user } = usePage<{ console: ConsoleShell }>().props.console;

    return (
        <SidebarMenu>
            <SidebarMenuItem>
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <SidebarMenuButton size="lg" aria-label="Menu akun">
                            <Avatar className="rounded-lg after:rounded-lg">
                                <AvatarFallback className="rounded-lg font-semibold">
                                    {initials(user.name)}
                                </AvatarFallback>
                            </Avatar>
                            <span className="grid min-w-0 flex-1 text-left leading-tight">
                                <span className="truncate font-medium">{user.name}</span>
                                <span className="truncate text-xs">{user.email}</span>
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
    );
}
