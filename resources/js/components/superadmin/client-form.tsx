import { useState } from 'react';

import { ReasonFields, canSend, proof, useChange } from '@/components/superadmin/change';
import type { Admin } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Spinner } from '@/components/ui/spinner';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';

export interface ClientSettings {
    id: number;
    name: string;
    public: boolean;
    appCode: string | null;
    redirectUris: string[];
    postLogoutRedirectUri: string | null;
    launchUrl: string | null;
    backchannelLogoutUri: string | null;
    eventsUri: string | null;
    billingPage: boolean;
}

const NONE = '__none';

/** Registers an application as an SSO client, or changes the settings of one. */
export function ClientSheet({
    admin,
    client,
    applications,
    open,
    onOpenChange,
}: {
    admin: Admin;
    client?: ClientSettings;
    applications: { code: string; area: string }[];
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { send, processing, errors, clear } = useChange();
    const [name, setName] = useState(client?.name ?? '');
    const [uris, setUris] = useState(client?.redirectUris.join('\n') ?? '');
    const [logout, setLogout] = useState(client?.postLogoutRedirectUri ?? '');
    const [app, setApp] = useState(client?.appCode ?? NONE);
    const [launch, setLaunch] = useState(client?.launchUrl ?? '');
    const [backchannel, setBackchannel] = useState(client?.backchannelLogoutUri ?? '');
    const [events, setEvents] = useState(client?.eventsUri ?? '');
    const [confidential, setConfidential] = useState(true);
    const [billingPage, setBillingPage] = useState(client?.billingPage ?? false);
    const [reason, setReason] = useState('');
    const [otp, setOtp] = useState('');

    // The billing API is asked with a secret, about one application of the catalog.
    const mayBill = app !== NONE && (client ? !client.public : confidential);

    const close = (next: boolean) => {
        if (!next) {
            clear();
            setReason('');
            setOtp('');
        }
        onOpenChange(next);
    };

    const field = (
        id: string,
        label: string,
        value: string,
        set: (value: string) => void,
        hint?: string,
        placeholder?: string,
    ) => (
        <Field data-invalid={errors[id] ? true : undefined} className="gap-2">
            <FieldLabel htmlFor={`client-${id}`}>{label}</FieldLabel>
            <Input
                id={`client-${id}`}
                value={value}
                onChange={(event) => set(event.target.value)}
                placeholder={placeholder}
                aria-invalid={errors[id] ? true : undefined}
            />
            {hint && <FieldDescription>{hint}</FieldDescription>}
            {errors[id] && <FieldError>{errors[id]}</FieldError>}
        </Field>
    );

    return (
        <Sheet open={open} onOpenChange={close}>
            <SheetContent className="w-full overflow-y-auto sm:max-w-xl">
                <form
                    noValidate
                    className="flex min-h-full flex-col"
                    onSubmit={(event) => {
                        event.preventDefault();
                        send(
                            client ? 'put' : 'post',
                            client ? `/superadmin/clients/${client.id}` : '/superadmin/clients',
                            {
                                name,
                                redirect_uris: uris,
                                post_logout_redirect_uri: logout,
                                app_code: app === NONE ? '' : app,
                                launch_url: launch,
                                backchannel_logout_uri: backchannel,
                                events_uri: events,
                                ...(client ? {} : { confidential }),
                                billing_page: mayBill && billingPage,
                                ...proof(reason, otp),
                            },
                            () => close(false),
                        );
                    }}
                >
                    <SheetHeader>
                        <SheetTitle>{client ? `Ubah ${client.name}` : 'Daftarkan klien SSO'}</SheetTitle>
                        <SheetDescription>
                            Aplikasi yang masuk lewat SSO ini. Semua alamat harus https (http hanya untuk localhost).
                        </SheetDescription>
                    </SheetHeader>
                    <FieldGroup className="flex-1 gap-4 px-4">
                        {field('name', 'Nama aplikasi', name, setName, undefined, 'Portal Karyawan')}
                        <Field data-invalid={errors.redirect_uris ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="client-uris">Alamat kembali (redirect URI)</FieldLabel>
                            <Textarea
                                id="client-uris"
                                rows={3}
                                value={uris}
                                onChange={(event) => setUris(event.target.value)}
                                placeholder="https://portal.contoh.id/callback"
                                className="font-mono text-xs"
                                aria-invalid={errors.redirect_uris ? true : undefined}
                            />
                            <FieldDescription>
                                Satu alamat per baris. Aplikasi ponsel (tanpa secret) boleh memakai skemanya sendiri,
                                misalnya com.contoh.aplikasi://callback.
                            </FieldDescription>
                            {errors.redirect_uris && <FieldError>{errors.redirect_uris}</FieldError>}
                        </Field>
                        {field('post_logout_redirect_uri', 'Alamat setelah keluar', logout, setLogout, 'Opsional.')}
                        <Field data-invalid={errors.app_code ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="client-app">Aplikasi katalog</FieldLabel>
                            <Select value={app} onValueChange={setApp}>
                                <SelectTrigger id="client-app" className="w-full">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NONE}>Bukan aplikasi katalog</SelectItem>
                                    {applications.map((item) => (
                                        <SelectItem key={item.code} value={item.code}>
                                            {item.code} · {item.area}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            <FieldDescription>
                                Bila dipilih, hanya anggota tenant yang mengaktifkannya (dan diberi akses) yang bisa
                                masuk.
                            </FieldDescription>
                            {errors.app_code && <FieldError>{errors.app_code}</FieldError>}
                        </Field>
                        {app !== NONE &&
                            field(
                                'launch_url',
                                'Alamat peluncuran',
                                launch,
                                setLaunch,
                                'Tujuan tombol “Buka” di Console.',
                            )}
                        {field(
                            'backchannel_logout_uri',
                            'Alamat logout back-channel',
                            backchannel,
                            setBackchannel,
                            'Dipanggil saat orang keluar atau akses dicabut.',
                        )}
                        {field(
                            'events_uri',
                            'Alamat pemberitahuan akun',
                            events,
                            setEvents,
                            'Menerima kabar perubahan profil, peran, dan penonaktifan.',
                        )}
                        {!client && (
                            <Field
                                orientation="horizontal"
                                className="items-center justify-between gap-4 rounded-lg border p-3"
                            >
                                <div>
                                    <FieldLabel htmlFor="client-confidential">Punya secret (klien rahasia)</FieldLabel>
                                    <FieldDescription>
                                        Matikan untuk aplikasi peramban atau ponsel yang tidak bisa menyimpan secret.
                                    </FieldDescription>
                                </div>
                                <Switch
                                    id="client-confidential"
                                    checked={confidential}
                                    onCheckedChange={setConfidential}
                                />
                            </Field>
                        )}
                        {mayBill && (
                            <Field
                                orientation="horizontal"
                                data-invalid={errors.billing_page ? true : undefined}
                                className="items-center justify-between gap-4 rounded-lg border p-3"
                            >
                                <div>
                                    <FieldLabel htmlFor="client-billing">Punya halaman tagihan</FieldLabel>
                                    <FieldDescription>
                                        Aplikasi menampilkan dan membayar tagihannya sendiri. Owner dan admin tetap bisa
                                        masuk saat langganan habis. Isi dulu kuota kredit pada harga aplikasinya.
                                    </FieldDescription>
                                    {errors.billing_page && <FieldError>{errors.billing_page}</FieldError>}
                                </div>
                                <Switch id="client-billing" checked={billingPage} onCheckedChange={setBillingPage} />
                            </Field>
                        )}
                        <ReasonFields
                            admin={admin}
                            reason={reason}
                            onReason={setReason}
                            code={otp}
                            onCode={setOtp}
                            errors={errors}
                            shown={[
                                'name',
                                'redirect_uris',
                                'post_logout_redirect_uri',
                                'app_code',
                                'launch_url',
                                'backchannel_logout_uri',
                                'events_uri',
                                ...(mayBill ? ['billing_page'] : []),
                            ]}
                        />
                    </FieldGroup>
                    <SheetFooter className="flex-row justify-end">
                        <Button type="button" variant="outline" onClick={() => close(false)}>
                            Batal
                        </Button>
                        <Button type="submit" disabled={processing || !canSend(admin, reason, otp)}>
                            {processing && <Spinner />}
                            {client ? 'Simpan perubahan' : 'Daftarkan'}
                        </Button>
                    </SheetFooter>
                </form>
            </SheetContent>
        </Sheet>
    );
}
