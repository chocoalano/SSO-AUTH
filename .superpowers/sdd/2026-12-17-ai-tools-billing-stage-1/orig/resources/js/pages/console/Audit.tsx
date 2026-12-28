import { CalendarClock, History, Users } from 'lucide-react';
import { useState } from 'react';

import { ActivityList, categories, describe } from '@/components/console/activity';
import type { AuditEntry, Category } from '@/components/console/activity';
import { Pagination, usePages } from '@/components/console/pages';
import { Stat, Stats } from '@/components/console/stat';
import { clock, longDay, shortDate } from '@/components/console/time';
import { Toolbar } from '@/components/console/toolbar';
import type { ConsoleShell } from '@/components/console/types';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyHeader, EmptyTitle } from '@/components/ui/empty';
import ConsoleLayout from '@/layouts/ConsoleLayout';

export default function Audit({ events }: { console: ConsoleShell; events: AuditEntry[] }) {
    const [filter, setFilter] = useState('all');
    const [query, setQuery] = useState('');

    const needle = query.trim().toLowerCase();
    const shown = events.filter((event) => {
        const [label, category] = describe(event);

        return (
            (filter === 'all' || category === filter) &&
            `${label} ${event.actor ?? 'Sistem'} ${event.target ?? ''}`.toLowerCase().includes(needle)
        );
    });
    const days = new Map<string, AuditEntry[]>();
    const pages = usePages(shown);
    for (const event of pages.shown) {
        const day = longDay(event.at);
        days.set(day, [...(days.get(day) ?? []), event]);
    }
    const actors = new Set(events.map((event) => event.actor).filter(Boolean)).size;
    const latest = events[0];

    return (
        <ConsoleLayout title="Jejak audit" subtitle="100 perubahan terakhir. Catatan ini tidak bisa disunting.">
            <Stats>
                <Stat
                    label="Perubahan tercatat"
                    value={events.length}
                    hint="Ditampilkan paling banyak 100"
                    icon={History}
                />
                <Stat label="Pelaku" value={actors} hint="Orang yang membuat perubahan" icon={Users} />
                <Stat
                    label="Perubahan terakhir"
                    value={latest ? shortDate(latest.at) : '–'}
                    hint={latest ? `${clock(latest.at)} · ${describe(latest)[0]}` : 'Belum ada catatan'}
                    icon={CalendarClock}
                />
            </Stats>

            <div className="mt-6">
                <Toolbar
                    filters={[
                        { value: 'all', label: 'Semua', count: events.length },
                        ...(Object.keys(categories) as Category[]).map((category) => ({
                            value: category,
                            label: categories[category].label,
                            count: events.filter((event) => describe(event)[1] === category).length,
                        })),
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
                    placeholder="Cari pelaku atau sasaran"
                />
            </div>

            {shown.length === 0 && (
                <Empty className="mt-4 border bg-background">
                    <EmptyHeader>
                        <EmptyTitle>Tidak ada catatan yang cocok.</EmptyTitle>
                    </EmptyHeader>
                </Empty>
            )}

            <div className="mt-4 grid gap-4">
                {[...days].map(([day, entries]) => (
                    <Card key={day} className="gap-4">
                        <CardHeader>
                            <CardTitle className="text-sm">{day}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <ActivityList entries={entries} />
                        </CardContent>
                    </Card>
                ))}
            </div>
            <Pagination {...pages.controls} />
        </ConsoleLayout>
    );
}
