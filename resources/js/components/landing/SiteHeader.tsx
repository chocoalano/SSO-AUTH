import { Link } from '@inertiajs/react';
import { Menu } from 'lucide-react';
import { useState } from 'react';

import { Logo } from '@/components/brand';
import { ThemeToggle } from '@/components/theme';
import { Button } from '@/components/ui/button';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { useAppName } from '@/hooks/use-app-name';

export const sections = [
    ['#aplikasi', 'Aplikasi'],
    ['#console', 'Console'],
    ['#sso', 'Sekali masuk'],
    ['#keamanan', 'Keamanan'],
    ['#pengembang', 'Pengembang'],
];

export default function SiteHeader({ signedIn }: { signedIn: boolean }) {
    const appName = useAppName();
    const [open, setOpen] = useState(false);

    return (
        <header className="sticky top-0 z-30 border-b bg-background/80 px-4 backdrop-blur md:px-6">
            <div className="mx-auto flex h-16 max-w-7xl items-center gap-6">
                <Link href="/" aria-label={`${appName}, ke halaman depan`}>
                    <Logo />
                </Link>

                <nav aria-label="Utama" className="hidden flex-1 justify-center lg:flex">
                    <ul className="flex">
                        {sections.map(([href, label]) => (
                            <li key={href}>
                                <Button asChild variant="ghost" className="text-muted-foreground">
                                    <a href={href}>{label}</a>
                                </Button>
                            </li>
                        ))}
                    </ul>
                </nav>

                <div className="ml-auto flex items-center gap-1 sm:gap-2">
                    <ThemeToggle />
                    {signedIn ? (
                        <Button asChild variant="default">
                            <Link href="/tenants">Buka console</Link>
                        </Button>
                    ) : (
                        <>
                            <Button asChild variant="ghost">
                                <Link href="/login">Masuk</Link>
                            </Button>
                            <Button asChild variant="default">
                                <Link href="/register">Daftar</Link>
                            </Button>
                        </>
                    )}

                    <Sheet open={open} onOpenChange={setOpen}>
                        <SheetTrigger asChild>
                            <Button variant="ghost" size="icon" aria-label="Buka menu" className="lg:hidden">
                                <Menu />
                            </Button>
                        </SheetTrigger>
                        <SheetContent side="right">
                            <SheetHeader>
                                <SheetTitle>
                                    <Logo />
                                </SheetTitle>
                                <SheetDescription>Menu halaman depan</SheetDescription>
                            </SheetHeader>
                            <ul className="grid gap-1 px-4">
                                {sections.map(([href, label]) => (
                                    <li key={href}>
                                        <Button asChild variant="ghost" size="lg" className="w-full justify-start">
                                            <a href={href} onClick={() => setOpen(false)}>
                                                {label}
                                            </a>
                                        </Button>
                                    </li>
                                ))}
                            </ul>
                        </SheetContent>
                    </Sheet>
                </div>
            </div>
        </header>
    );
}
