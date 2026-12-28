import { History } from 'lucide-react';

import { ListToolbar, PageFooter, useServerFilter } from '@/components/superadmin/list';
import { Blank, Timeline } from '@/components/superadmin/parts';
import type { Admin, EventRow, Paginated } from '@/components/superadmin/types';
import { Card, CardContent } from '@/components/ui/card';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    events: Paginated<EventRow>;
    filters: { q: string | null; kind: string | null };
}

export default function Audit({ events, filters }: Props) {
    const state = useServerFilter('/superadmin/audit', 'kind', filters);

    return (
        <SuperadminLayout
            title="Jejak audit"
            subtitle="Semua kejadian penting di platform, terbaru dulu. Catatan tidak bisa diubah atau dihapus dari sini."
        >
            <div className="grid gap-6">
                <ListToolbar
                    state={state}
                    placeholder="Cari kejadian atau pelaku"
                    tabs={[
                        { value: 'all', label: 'Semua' },
                        { value: 'admin', label: 'Tindakan operator' },
                        { value: 'tenant', label: 'Tenant' },
                        { value: 'security', label: 'Keamanan akun' },
                    ]}
                />
                {events.data.length === 0 ? (
                    <Blank icon={History} title="Tidak ada catatan yang cocok">
                        Ubah kata kunci atau filter di atas.
                    </Blank>
                ) : (
                    <Card>
                        <CardContent>
                            <Timeline events={events.data} />
                        </CardContent>
                    </Card>
                )}
                <PageFooter page={events} noun="catatan" />
            </div>
        </SuperadminLayout>
    );
}
