import { Link } from '@inertiajs/react';
import { cn } from 'cn';
import { ArrowRight, Check, Link2, Plus } from 'lucide-react';
import { useState } from 'react';

import { AppTile } from '@/components/console/app-tile';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Toggle } from '@/components/ui/toggle';

import type { BusinessApp } from './catalog';
import { groups, withRequirements } from './catalog';
import { useAppName } from '@/hooks/use-app-name';

export default function AppPicker({ apps, signedIn }: { apps: BusinessApp[]; signedIn: boolean }) {
    const appName = useAppName();
    const [chosen, setChosen] = useState<string[]>(['POS']);
    const active = withRequirements(apps, chosen);
    const added = active.filter((app) => !chosen.includes(app.code));

    const toggle = (code: string) =>
        setChosen((current) => (current.includes(code) ? current.filter((item) => item !== code) : [...current, code]));

    return (
        <>
            <div className="mt-10 grid gap-4 lg:grid-cols-3">
                {groups.map((group) => (
                    <Card key={group.key} data-reveal className="gap-4">
                        <CardHeader>
                            <CardTitle className="text-lg">{group.title}</CardTitle>
                            <CardDescription className="min-h-10">{group.note}</CardDescription>
                        </CardHeader>
                        <CardContent className="grid gap-2">
                            {apps
                                .filter((app) => app.group === group.key)
                                .map((app) => {
                                    const picked = chosen.includes(app.code);
                                    const required = !picked && active.includes(app);

                                    return (
                                        <Toggle
                                            key={app.code}
                                            variant="outline"
                                            pressed={picked}
                                            onPressedChange={() => toggle(app.code)}
                                            className={cn(
                                                'h-auto w-full items-start justify-start gap-3 p-3 text-left whitespace-normal',
                                                'data-[state=on]:border-primary data-[state=on]:bg-secondary',
                                                required && 'border-dashed border-primary bg-muted',
                                            )}
                                        >
                                            <AppTile code={app.code} />
                                            <span className="min-w-0 flex-1">
                                                <span className="flex flex-wrap items-center justify-between gap-x-2">
                                                    <span className="font-semibold">{app.code}</span>
                                                    <span className="flex items-center gap-1 text-xs">
                                                        {picked ? <Check /> : required ? <Link2 /> : <Plus />}
                                                        {picked ? 'Dipilih' : required ? 'Ikut aktif' : 'Pilih'}
                                                    </span>
                                                </span>
                                                <span className="block text-xs">{app.area}</span>
                                                <span className="mt-1 block text-xs leading-relaxed font-normal text-muted-foreground">
                                                    {app.summary}
                                                </span>
                                            </span>
                                        </Toggle>
                                    );
                                })}
                        </CardContent>
                    </Card>
                ))}
            </div>

            <Card className="mt-4 bg-primary text-primary-foreground">
                <CardContent className="flex flex-col items-start gap-4 md:flex-row md:items-center md:justify-between">
                    <p aria-live="polite" className="text-lg">
                        {active.length === 0 ? (
                            'Belum ada aplikasi dipilih.'
                        ) : (
                            <>
                                <strong className="font-semibold">{active.map((app) => app.code).join(' + ')}</strong>
                                {added.length > 0 &&
                                    ` · ${added.map((app) => app.code).join(' dan ')} ikut karena wajib`}
                            </>
                        )}
                    </p>
                    <Button asChild variant="secondary" size="lg" className="shrink-0">
                        <Link href={signedIn ? '/tenants' : '/register'}>
                            {signedIn ? 'Buka console' : `Buat akun ${appName}`} <ArrowRight />
                        </Link>
                    </Button>
                </CardContent>
            </Card>
            <p className="mt-3 text-sm text-muted-foreground">
                Aplikasi bisnis masih dibangun. Yang tersedia sekarang: akun {appName}, sekali masuk, dan console.
            </p>
        </>
    );
}
