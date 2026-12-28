import { Form, router } from '@inertiajs/react';
import { Check, Minus, MoreHorizontal, Pause, Play, Trash2, UserCheck, UserPlus, UserX, Users } from 'lucide-react';
import { useState } from 'react';

import { Confirm } from '@/components/confirm';
import { AccessDialog, AccessSummary } from '@/components/console/app-access';
import type { Access } from '@/components/console/app-access';
import { Pagination, usePages } from '@/components/console/pages';
import { Person } from '@/components/console/person';
import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import { Toolbar } from '@/components/console/toolbar';
import type { ConsoleShell, Role } from '@/components/console/types';
import { consoleRoles, roleLabels } from '@/components/console/types';
import { SubmitButton, TextField } from '@/components/fields';
import { StatusBadge } from '@/components/status-badge';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { FieldError } from '@/components/ui/field';
import { Label } from '@/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import ConsoleLayout from '@/layouts/ConsoleLayout';
import { useAppName } from '@/hooks/use-app-name';

interface Member {
    id: number;
    name: string | null;
    email: string;
    role: Role;
    status: 'active' | 'invited' | 'suspended';
    since: string;
    isYou: boolean;
    access: Access;
}

const statuses = {
    active: { label: 'Aktif', tone: 'success' },
    invited: { label: 'Diundang', tone: 'warning' },
    suspended: { label: 'Ditangguhkan', tone: 'danger' },
} as const;

const roleNotes: Record<Role, string> = {
    owner: 'Kendali penuh, termasuk mengatur sesama pemilik.',
    admin: 'Mengelola anggota, aplikasi, perusahaan, dan tagihan.',
    member: 'Melihat tenant. Aplikasi yang boleh dibuka diatur per orang.',
    employee: 'Hanya membuka aplikasi yang diberikan. Tanpa akses console.',
};

const permissions: [string, Role[]][] = [
    ['Melihat ringkasan, perusahaan, dan anggota', ['owner', 'admin', 'member']],
    ['Mengelola perusahaan, aplikasi, dan anggota', ['owner', 'admin']],
    ['Mengatur siapa boleh membuka tiap aplikasi', ['owner', 'admin']],
    ['Membuka tagihan dan jejak audit', ['owner', 'admin']],
    ['Mengangkat atau mengubah pemilik', ['owner']],
];

export default function Members({
    console,
    members,
    employees,
    applications,
}: {
    console: ConsoleShell;
    members: Member[];
    /** Absent for plain members, who may not see who the employees are. */
    employees: Member[] | null;
    applications: string[];
}) {
    const appName = useAppName();
    const root = `/t/${console.tenant!.slug}/members`;
    const isOwner = console.tenant!.role === 'owner';
    const roles = consoleRoles.filter((role) => isOwner || role !== 'owner');
    const [tab, setTab] = useState('members');
    const staff = tab === 'members' || employees === null;
    const people = staff ? members : employees;
    // An employee can be raised to a console role, never the other way around.
    const selectable: Role[] = staff ? roles : ['employee', ...roles.filter((role) => role !== 'owner')];
    const noun = staff ? 'anggota' : 'karyawan';
    const [filter, setFilter] = useState('all');
    const [query, setQuery] = useState('');
    const [removing, setRemoving] = useState<Member | null>(null);
    const [granting, setGranting] = useState<number | null>(null);
    // Read from the props each render, so the dialog shows what the server just saved.
    const grantee = people.find((member) => member.id === granting);

    const count = (status: Member['status']) => people.filter((member) => member.status === status).length;
    const needle = query.trim().toLowerCase();
    const shown = people.filter(
        (member) =>
            (filter === 'all' || member.status === filter) &&
            `${member.name ?? ''} ${member.email}`.toLowerCase().includes(needle),
    );

    const pages = usePages(shown);

    return (
        <ConsoleLayout
            title="Anggota"
            subtitle="Orang di tenant ini dan aplikasi yang boleh mereka buka."
            actions={console.canManage && <InviteDialog action={root} roles={roles} />}
        >
            {employees !== null && (
                <Tabs
                    value={tab}
                    onValueChange={(value) => {
                        setTab(value);
                        setFilter('all');
                        setQuery('');
                        pages.reset();
                    }}
                    className="mb-4"
                >
                    <TabsList>
                        <TabsTrigger value="members" className="px-4">
                            Anggota ({members.length})
                        </TabsTrigger>
                        <TabsTrigger value="employees" className="px-4">
                            Karyawan ({employees.length})
                        </TabsTrigger>
                    </TabsList>
                </Tabs>
            )}

            <Stats>
                <Stat label="Total" value={people.length} hint="Termasuk undangan" icon={Users} />
                <Stat label="Aktif" value={count('active')} hint="Bisa masuk sekarang" icon={UserCheck} />
                <Stat
                    label="Menunggu"
                    value={count('invited')}
                    hint="Undangan belum diterima"
                    icon={UserPlus}
                    tone={count('invited') > 0 ? 'warning' : 'default'}
                />
                <Stat
                    label="Ditangguhkan"
                    value={count('suspended')}
                    hint="Akses ditutup sementara"
                    icon={UserX}
                    tone={count('suspended') > 0 ? 'danger' : 'default'}
                />
            </Stats>

            <div className="mt-6">
                <Toolbar
                    filters={[
                        { value: 'all', label: 'Semua', count: people.length },
                        { value: 'active', label: 'Aktif', count: count('active') },
                        { value: 'invited', label: 'Diundang', count: count('invited') },
                        { value: 'suspended', label: 'Ditangguhkan', count: count('suspended') },
                    ]}
                    filter={filter}
                    onFilter={(value) => {
                        setFilter(value);
                        pages.reset();
                    }}
                    query={query}
                    onQuery={(value) => {
                        setQuery(value);
                        pages.reset();
                    }}
                    placeholder="Cari nama atau email"
                />
            </div>

            <Card className="mt-3 overflow-hidden py-0">
                {/* On a phone each row stacks, so the role and the menu stay on screen. */}
                <Table className="max-sm:block">
                    <TableHeader className="bg-muted max-sm:hidden">
                        <TableRow>
                            <TableHead className="pl-5">{staff ? 'Anggota' : 'Karyawan'}</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead>Peran</TableHead>
                            <TableHead>Aplikasi</TableHead>
                            <TableHead className="hidden xl:table-cell">Ditambahkan</TableHead>
                            <TableHead className="w-14 pr-5">
                                <span className="sr-only">Tindakan</span>
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody className="max-sm:block">
                        {pages.shown.map((member) => {
                            const editable = console.canManage && (isOwner || member.role !== 'owner');

                            return (
                                <TableRow
                                    key={member.id}
                                    data-member={member.email}
                                    className="max-sm:flex max-sm:flex-wrap max-sm:items-center max-sm:pb-2"
                                >
                                    <TableCell className="py-3 pl-5 max-sm:w-[calc(100%-4rem)] max-sm:pl-4">
                                        <div className="flex items-center gap-3">
                                            <Person name={member.name ?? member.email} />
                                            <div className="min-w-0 max-sm:break-all max-sm:whitespace-normal">
                                                <p className="font-medium">
                                                    {member.name ?? member.email}
                                                    {member.isYou && (
                                                        <Badge variant="secondary" className="ml-2">
                                                            Anda
                                                        </Badge>
                                                    )}
                                                </p>
                                                <p className="text-muted-foreground">
                                                    {member.name ? member.email : `Belum punya akun ${appName}`}
                                                </p>
                                            </div>
                                        </div>
                                    </TableCell>
                                    <TableCell className="max-sm:order-1 max-sm:pl-16">
                                        <StatusBadge tone={statuses[member.status].tone}>
                                            {statuses[member.status].label}
                                        </StatusBadge>
                                    </TableCell>
                                    <TableCell className="max-sm:order-1">
                                        {editable ? (
                                            <Select
                                                value={member.role}
                                                onValueChange={(role) =>
                                                    router.put(
                                                        `${root}/${member.id}`,
                                                        { role },
                                                        { preserveScroll: true },
                                                    )
                                                }
                                            >
                                                <SelectTrigger aria-label={`Peran ${member.email}`} className="w-32">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {selectable.map((role) => (
                                                        <SelectItem key={role} value={role}>
                                                            {roleLabels[role]}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        ) : (
                                            roleLabels[member.role]
                                        )}
                                    </TableCell>
                                    <TableCell className="max-sm:order-2 max-sm:w-full max-sm:pl-16 max-sm:whitespace-normal">
                                        <AccessSummary
                                            email={member.email}
                                            access={member.access}
                                            applications={applications}
                                            invited={member.status === 'invited'}
                                            onEdit={editable ? () => setGranting(member.id) : undefined}
                                        />
                                    </TableCell>
                                    <TableCell className="hidden text-muted-foreground xl:table-cell">
                                        {shortDate(member.since)}
                                    </TableCell>
                                    <TableCell className="pr-5 text-right max-sm:ml-auto max-sm:pr-3">
                                        {editable && (
                                            <DropdownMenu>
                                                <DropdownMenuTrigger asChild>
                                                    <Button
                                                        variant="ghost"
                                                        size="icon-sm"
                                                        aria-label={`Tindakan untuk ${member.email}`}
                                                    >
                                                        <MoreHorizontal />
                                                    </Button>
                                                </DropdownMenuTrigger>
                                                <DropdownMenuContent align="end" className="w-48">
                                                    {member.status !== 'invited' && !member.isYou && (
                                                        <>
                                                            <DropdownMenuItem
                                                                onSelect={() =>
                                                                    router.visit(`${root}/${member.id}/suspension`, {
                                                                        method:
                                                                            member.status === 'suspended'
                                                                                ? 'delete'
                                                                                : 'post',
                                                                        preserveScroll: true,
                                                                    })
                                                                }
                                                            >
                                                                {member.status === 'suspended' ? <Play /> : <Pause />}
                                                                {member.status === 'suspended'
                                                                    ? 'Pulihkan'
                                                                    : 'Tangguhkan'}
                                                            </DropdownMenuItem>
                                                            <DropdownMenuSeparator />
                                                        </>
                                                    )}
                                                    <DropdownMenuItem
                                                        variant="destructive"
                                                        onSelect={() => setRemoving(member)}
                                                    >
                                                        <Trash2 />
                                                        {member.status === 'invited'
                                                            ? 'Batalkan undangan'
                                                            : 'Cabut akses'}
                                                    </DropdownMenuItem>
                                                </DropdownMenuContent>
                                            </DropdownMenu>
                                        )}
                                    </TableCell>
                                </TableRow>
                            );
                        })}
                        {shown.length === 0 && (
                            <TableRow className="max-sm:block">
                                <TableCell colSpan={6} className="py-10 text-center text-muted-foreground max-sm:block">
                                    {people.length === 0 ? `Belum ada ${noun}.` : `Tidak ada ${noun} yang cocok.`}
                                </TableCell>
                            </TableRow>
                        )}
                    </TableBody>
                </Table>
            </Card>
            <Pagination {...pages.controls} />

            <Card className="mt-6">
                <CardHeader>
                    <CardTitle>Apa yang bisa dilakukan tiap peran</CardTitle>
                    <CardDescription>
                        Berlaku di console ini. Izin di dalam aplikasi diatur oleh aplikasinya sendiri.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead className="pl-0">Hak akses</TableHead>
                                {consoleRoles.map((role) => (
                                    <TableHead key={role} className="w-14 px-1 text-center sm:w-24">
                                        {roleLabels[role]}
                                    </TableHead>
                                ))}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {permissions.map(([label, allowed]) => (
                                <TableRow key={label}>
                                    <TableCell className="pl-0 whitespace-normal">{label}</TableCell>
                                    {consoleRoles.map((role) => (
                                        <TableCell key={role} className="px-1 text-center">
                                            {allowed.includes(role) ? (
                                                <Check
                                                    className="mx-auto size-4 text-emerald-600 dark:text-emerald-500"
                                                    aria-label="Ya"
                                                />
                                            ) : (
                                                <Minus
                                                    className="mx-auto size-4 text-muted-foreground/50"
                                                    aria-label="Tidak"
                                                />
                                            )}
                                        </TableCell>
                                    ))}
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            <AccessDialog
                person={grantee && { name: grantee.name ?? grantee.email, access: grantee.access }}
                action={`${root}/${grantee?.id}/apps`}
                applications={applications}
                onClose={() => setGranting(null)}
            />

            <Confirm
                open={removing !== null}
                onOpenChange={(open) => !open && setRemoving(null)}
                title={`Cabut ${removing?.email}?`}
                description="Orang ini tidak bisa lagi membuka tenant dan aplikasinya."
                action="Ya, cabut"
                onConfirm={() => router.delete(`${root}/${removing!.id}`, { preserveScroll: true })}
            />
        </ConsoleLayout>
    );
}

function InviteDialog({ action, roles }: { action: string; roles: Role[] }) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                <Button>
                    <UserPlus /> Undang anggota
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Undang anggota</DialogTitle>
                    <DialogDescription>
                        Undangan dikirim lewat email. Akses baru berlaku setelah diterima.
                    </DialogDescription>
                </DialogHeader>
                <Form
                    action={action}
                    method="post"
                    noValidate
                    options={{ preserveScroll: true }}
                    onSuccess={() => setOpen(false)}
                    className="grid gap-5"
                >
                    {({ errors, processing }) => (
                        <>
                            <TextField
                                label="Email"
                                name="email"
                                type="email"
                                placeholder="rekan@perusahaan.co.id"
                                error={errors.email}
                            />
                            <fieldset className="grid gap-2">
                                <legend className="mb-2 text-sm font-medium">Peran</legend>
                                <RadioGroup name="role" defaultValue="member" aria-label="Peran">
                                    {roles.map((role) => (
                                        <Label
                                            key={role}
                                            htmlFor={`role-${role}`}
                                            className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 has-data-[state=checked]:border-primary has-data-[state=checked]:bg-muted"
                                        >
                                            <RadioGroupItem id={`role-${role}`} value={role} />
                                            <span>
                                                <span className="block">{roleLabels[role]}</span>
                                                <span className="mt-1 block font-normal text-muted-foreground">
                                                    {roleNotes[role]}
                                                </span>
                                            </span>
                                        </Label>
                                    ))}
                                </RadioGroup>
                                {errors.role && <FieldError>{errors.role}</FieldError>}
                            </fieldset>
                            <SubmitButton processing={processing}>Kirim undangan</SubmitButton>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
