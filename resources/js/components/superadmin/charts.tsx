import { useState } from 'react';
import { Area, AreaChart, Bar, BarChart, CartesianGrid, XAxis, YAxis } from 'recharts';

import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    ChartContainer,
    ChartLegend,
    ChartLegendContent,
    ChartTooltip,
    ChartTooltipContent,
} from '@/components/ui/chart';
import type { ChartConfig } from '@/components/ui/chart';
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group';

const zone = 'Asia/Jakarta';
// en-CA writes YYYY-MM-DD, which is how the server names a day.
const key = new Intl.DateTimeFormat('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' });
const label = new Intl.DateTimeFormat('id-ID', { timeZone: zone, day: 'numeric', month: 'short' });
const month = new Intl.DateTimeFormat('id-ID', { timeZone: zone, month: 'short', year: '2-digit' });

/** The `days` days ending at `now` (unix seconds), oldest first, with whatever the server counted on each. */
export function fillDays<T extends { day: string }>(rows: T[], now: number, days: number, zero: Omit<T, 'day'>) {
    const byDay = new Map(rows.map((row) => [row.day, row]));

    return Array.from({ length: days }, (_, index) => {
        const at = new Date((now - (days - 1 - index) * 86_400) * 1000);
        const found = byDay.get(key.format(at));

        return { ...zero, ...found, day: label.format(at) } as Omit<T, 'day'> & { day: string };
    });
}

export const monthLabel = (value: string) => month.format(new Date(`${value}-15T12:00:00+07:00`));

// The accent sits under button text; as a line on the dark ground it needs the lighter chart shade.
const single = { theme: { light: 'var(--primary)', dark: 'var(--chart-2)' } };

const ranges = [
    ['90', '3 bulan'],
    ['30', '30 hari'],
    ['14', '14 hari'],
] as const;

interface SeriesProps {
    title: string;
    series: { id: string; label: string; rows: { day: string; count: number }[] }[];
    now: number;
}

/** Counts per day as an area, with a switch between the series and the span. */
export function TrendChart({ title, series, now }: SeriesProps) {
    const [range, setRange] = useState('30');
    const [chosen, setChosen] = useState(series[0]!.id);
    const current = series.find((item) => item.id === chosen)!;
    const days = fillDays(current.rows, now, Number(range), { count: 0 });
    const total = days.reduce((sum, day) => sum + day.count, 0);
    const config = { count: { label: current.label, ...single } } satisfies ChartConfig;
    const span = ranges.find(([value]) => value === range)![1];

    return (
        <Card className="@container/card">
            <CardHeader>
                <CardTitle>{title}</CardTitle>
                <CardDescription>
                    {total === 0 ? 'Belum ada' : `${total}`} {current.label.toLowerCase()} dalam {span} terakhir.
                </CardDescription>
                <CardAction className="flex flex-wrap justify-end gap-2">
                    {series.length > 1 && (
                        <ToggleGroup
                            type="single"
                            variant="outline"
                            size="sm"
                            value={chosen}
                            onValueChange={(value) => value && setChosen(value)}
                            aria-label="Jenis data"
                        >
                            {series.map((item) => (
                                <ToggleGroupItem key={item.id} value={item.id} className="px-3">
                                    {item.label}
                                </ToggleGroupItem>
                            ))}
                        </ToggleGroup>
                    )}
                    <ToggleGroup
                        type="single"
                        variant="outline"
                        size="sm"
                        value={range}
                        onValueChange={(value) => value && setRange(value)}
                        aria-label="Rentang waktu"
                    >
                        {ranges.map(([value, text]) => (
                            <ToggleGroupItem key={value} value={value} className="px-3">
                                {text}
                            </ToggleGroupItem>
                        ))}
                    </ToggleGroup>
                </CardAction>
            </CardHeader>
            <CardContent className="px-2 sm:px-6">
                <ChartContainer config={config} className="aspect-auto h-60 w-full">
                    <AreaChart accessibilityLayer data={days} margin={{ left: 0, right: 8 }}>
                        <defs>
                            <linearGradient id="fill-trend" x1="0" y1="0" x2="0" y2="1">
                                <stop offset="5%" stopColor="var(--color-count)" stopOpacity={0.35} />
                                <stop offset="95%" stopColor="var(--color-count)" stopOpacity={0.03} />
                            </linearGradient>
                        </defs>
                        <CartesianGrid vertical={false} />
                        <XAxis dataKey="day" tickLine={false} axisLine={false} tickMargin={8} minTickGap={32} />
                        <YAxis allowDecimals={false} tickLine={false} axisLine={false} width={28} />
                        <ChartTooltip content={<ChartTooltipContent indicator="dot" />} />
                        <Area
                            dataKey="count"
                            type="monotone"
                            fill="url(#fill-trend)"
                            stroke="var(--color-count)"
                            strokeWidth={2}
                            isAnimationActive={false}
                        />
                    </AreaChart>
                </ChartContainer>
            </CardContent>
        </Card>
    );
}

// Delivered and failed keep the same two colours in light and dark; both pass the colour-blind check.
const outcome = {
    delivered: { label: 'Terkirim', color: '#2a78d6' },
    failed: { label: 'Gagal', color: '#dc3c3d' },
} satisfies ChartConfig;

/** Notices per day that arrived and that did not, stacked, with the surface showing between the two. */
export function DeliveryChart({
    rows,
    now,
    title = 'Pemberitahuan ke aplikasi',
    days = 14,
}: {
    rows: { day: string; delivered: number; failed: number }[];
    now: number;
    title?: string;
    days?: number;
}) {
    const data = fillDays(rows, now, days, { delivered: 0, failed: 0 });
    const delivered = data.reduce((sum, day) => sum + day.delivered, 0);
    const failed = data.reduce((sum, day) => sum + day.failed, 0);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{title}</CardTitle>
                <CardDescription>
                    {delivered + failed === 0
                        ? `Belum ada pemberitahuan dalam ${days} hari terakhir.`
                        : `${delivered} terkirim, ${failed} gagal dalam ${days} hari terakhir.`}
                </CardDescription>
            </CardHeader>
            <CardContent className="px-2 sm:px-6">
                <div className="relative">
                    {delivered + failed === 0 && <EmptyHint />}
                    <ChartContainer config={outcome} className="aspect-auto h-60 w-full">
                        <BarChart accessibilityLayer data={data} margin={{ left: 0, right: 8 }}>
                            <CartesianGrid vertical={false} />
                            <XAxis dataKey="day" tickLine={false} axisLine={false} tickMargin={8} minTickGap={24} />
                            <YAxis allowDecimals={false} tickLine={false} axisLine={false} width={28} />
                            <ChartTooltip content={<ChartTooltipContent indicator="dot" />} />
                            <ChartLegend content={<ChartLegendContent />} />
                            <Bar
                                dataKey="delivered"
                                stackId="outcome"
                                fill="var(--color-delivered)"
                                stroke="var(--card)"
                                strokeWidth={2}
                                radius={[0, 0, 4, 4]}
                                isAnimationActive={false}
                            />
                            <Bar
                                dataKey="failed"
                                stackId="outcome"
                                fill="var(--color-failed)"
                                stroke="var(--card)"
                                strokeWidth={2}
                                radius={[4, 4, 0, 0]}
                                isAnimationActive={false}
                            />
                        </BarChart>
                    </ChartContainer>
                </div>
            </CardContent>
        </Card>
    );
}

/** Paid invoices per month, in rupiah. */
export function RevenueChart({
    rows,
    format,
}: {
    rows: { month: string; amount: number }[];
    format: (n: number) => string;
}) {
    const config = { amount: { label: 'Pemasukan', ...single } } satisfies ChartConfig;
    const total = rows.reduce((sum, row) => sum + row.amount, 0);
    const data = rows.map((row) => ({ ...row, label: monthLabel(row.month) }));

    return (
        <Card>
            <CardHeader>
                <CardTitle>Pemasukan per bulan</CardTitle>
                <CardDescription>
                    {rows.length === 0
                        ? 'Belum ada tagihan lunas dalam setahun terakhir.'
                        : `${format(total)} dalam setahun terakhir.`}
                </CardDescription>
            </CardHeader>
            <CardContent className="px-2 sm:px-6">
                <div className="relative">
                    {rows.length === 0 && <EmptyHint />}
                    <ChartContainer config={config} className="aspect-auto h-60 w-full">
                        <BarChart accessibilityLayer data={data} margin={{ left: 0, right: 8 }}>
                            <CartesianGrid vertical={false} />
                            <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} />
                            <YAxis
                                tickLine={false}
                                axisLine={false}
                                width={44}
                                tickFormatter={(value: number) =>
                                    value >= 1_000_000 ? `${value / 1_000_000} jt` : `${value / 1000} rb`
                                }
                            />
                            <ChartTooltip
                                content={
                                    <ChartTooltipContent
                                        indicator="dot"
                                        formatter={(value) => (
                                            <span className="font-mono tabular-nums">{format(Number(value))}</span>
                                        )}
                                    />
                                }
                            />
                            <Bar
                                dataKey="amount"
                                fill="var(--color-amount)"
                                radius={[4, 4, 0, 0]}
                                isAnimationActive={false}
                            />
                        </BarChart>
                    </ChartContainer>
                </div>
            </CardContent>
        </Card>
    );
}

/** Laid over a chart that has nothing to draw, so an empty plot is not mistaken for a broken one. */
function EmptyHint() {
    return (
        <p className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center pb-8 text-sm text-muted-foreground">
            Belum ada data
        </p>
    );
}
