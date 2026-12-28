import { useState } from 'react';
import { Area, AreaChart, CartesianGrid, XAxis, YAxis } from 'recharts';

import { perDay } from '@/components/console/time';
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { ChartContainer, ChartTooltip, ChartTooltipContent } from '@/components/ui/chart';
import type { ChartConfig } from '@/components/ui/chart';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group';

// The accent is made to sit under button text; as a line on the dark ground it needs the lighter chart shade.
const config = {
    count: { label: 'Perubahan', theme: { light: 'var(--primary)', dark: 'var(--chart-2)' } },
} satisfies ChartConfig;

const ranges = [
    ['90', '3 bulan'],
    ['30', '30 hari'],
    ['7', '7 hari'],
] as const;

/** The interactive area chart of shadcn's dashboard, over the tenant's recorded changes. */
export function ActivityChart({ until, at }: { until: string; at: string[] }) {
    const [range, setRange] = useState('30');
    const days = perDay(until, at, Number(range));
    const total = days.reduce((sum, day) => sum + day.count, 0);
    const period = ranges.find(([value]) => value === range)![1];

    return (
        <Card className="@container/card">
            <CardHeader>
                <CardTitle>Aktivitas tenant</CardTitle>
                <CardDescription>
                    {total === 0 ? 'Belum ada perubahan' : `${total} perubahan`} dalam {period} terakhir.
                </CardDescription>
                <CardAction>
                    <ToggleGroup
                        type="single"
                        variant="outline"
                        value={range}
                        onValueChange={(value) => value && setRange(value)}
                        aria-label="Rentang waktu"
                        className="hidden *:data-[slot=toggle-group-item]:px-4! @[540px]/card:flex"
                    >
                        {ranges.map(([value, label]) => (
                            <ToggleGroupItem key={value} value={value}>
                                {label}
                            </ToggleGroupItem>
                        ))}
                    </ToggleGroup>
                    <Select value={range} onValueChange={setRange}>
                        <SelectTrigger size="sm" aria-label="Rentang waktu" className="w-28 @[540px]/card:hidden">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {ranges.map(([value, label]) => (
                                <SelectItem key={value} value={value}>
                                    {label}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </CardAction>
            </CardHeader>
            <CardContent className="px-2 sm:px-6">
                <ChartContainer config={config} className="aspect-auto h-62 w-full">
                    <AreaChart accessibilityLayer data={days} margin={{ left: 0, right: 8 }}>
                        <defs>
                            <linearGradient id="fill-activity" x1="0" y1="0" x2="0" y2="1">
                                <stop offset="5%" stopColor="var(--color-count)" stopOpacity={0.35} />
                                <stop offset="95%" stopColor="var(--color-count)" stopOpacity={0.03} />
                            </linearGradient>
                        </defs>
                        <CartesianGrid vertical={false} />
                        <XAxis dataKey="day" tickLine={false} axisLine={false} tickMargin={8} minTickGap={32} />
                        <YAxis allowDecimals={false} tickLine={false} axisLine={false} width={28} />
                        <ChartTooltip content={<ChartTooltipContent indicator="dot" />} />
                        {/* Monotone, so a quiet day never dips below zero. */}
                        <Area
                            dataKey="count"
                            type="monotone"
                            fill="url(#fill-activity)"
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
