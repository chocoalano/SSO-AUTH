import { Monitor, Moon, Sun } from 'lucide-react';
import { useSyncExternalStore } from 'react';

import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

type Theme = 'light' | 'dark' | 'system';

// The script in `resources/views/app.html` reads the same key before the page is painted.
const key = 'theme';
const listeners = new Set<() => void>();

function stored(): Theme {
    const value = localStorage.getItem(key);

    return value === 'light' || value === 'dark' ? value : 'system';
}

function apply() {
    const theme = stored();
    const dark = theme === 'dark' || (theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);

    document.documentElement.classList.toggle('dark', dark);
}

function choose(theme: string) {
    if (theme === 'system') {
        localStorage.removeItem(key);
    } else {
        localStorage.setItem(key, theme);
    }

    apply();
    listeners.forEach((listener) => listener());
}

/** Follows the operating system, and a choice made in another tab. */
export function watchTheme() {
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', apply);
    addEventListener('storage', apply);
}

const subscribe = (listener: () => void) => {
    listeners.add(listener);

    return () => listeners.delete(listener);
};

export function ThemeToggle({ className }: { className?: string }) {
    const theme = useSyncExternalStore(subscribe, stored, () => 'system');

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="icon" aria-label="Tema tampilan" className={className}>
                    {/* Chosen by CSS, so the server and the browser render the same markup. */}
                    <Sun className="dark:hidden" />
                    <Moon className="hidden dark:block" />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                <DropdownMenuRadioGroup value={theme} onValueChange={choose}>
                    <DropdownMenuRadioItem value="light">
                        <Sun /> Terang
                    </DropdownMenuRadioItem>
                    <DropdownMenuRadioItem value="dark">
                        <Moon /> Gelap
                    </DropdownMenuRadioItem>
                    <DropdownMenuRadioItem value="system">
                        <Monitor /> Ikuti sistem
                    </DropdownMenuRadioItem>
                </DropdownMenuRadioGroup>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
