import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { Toolbar } from '@/components/console/toolbar';
import type { Paginated } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import {
    Pagination,
    PaginationContent,
    PaginationItem,
    PaginationLink,
    PaginationNext,
    PaginationPrevious,
} from '@/components/ui/pagination';

interface Filters {
    q: string | null;
    [key: string]: string | null;
}

/**
 * A list filtered on the server: typing waits a moment, choosing a tab goes at once, and either
 * goes back to the first page.
 */
export function useServerFilter(path: string, key: string, initial: Filters) {
    const [query, setQuery] = useState(initial.q ?? '');
    const [filter, setFilter] = useState(initial[key] ?? '');
    const first = useRef(true);

    const visit = (q: string, chosen: string) =>
        router.get(
            path,
            { q: q || undefined, [key]: chosen || undefined },
            { preserveState: true, preserveScroll: true, replace: true },
        );

    useEffect(() => {
        if (first.current) {
            first.current = false;

            return;
        }

        const timer = setTimeout(() => visit(query, filter), 300);

        return () => clearTimeout(timer);
        // The visit only reads the two values that restart it.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [query]);

    return {
        query,
        onQuery: setQuery,
        filter: filter || 'all',
        onFilter: (value: string) => {
            const next = value === 'all' ? '' : value;
            setFilter(next);
            visit(query, next);
        },
    };
}

type Tabs = { value: string; label: string; count?: number }[];

export function ListToolbar({
    tabs,
    placeholder,
    state,
}: {
    tabs: Tabs;
    placeholder: string;
    state: ReturnType<typeof useServerFilter>;
}) {
    return (
        <Toolbar
            filters={tabs}
            filter={state.filter}
            onFilter={state.onFilter}
            query={state.query}
            onQuery={state.onQuery}
            placeholder={placeholder}
        />
    );
}

/** The footer of a list the server cuts into pages. */
export function PageFooter({ page, noun }: { page: Paginated<unknown>; noun: string }) {
    if (page.total === 0) {
        return null;
    }

    // The previous and next entries of `links` carry page numbers too; only the numbered ones are shown.
    const numbered = page.links.filter((link) => /^\d+$/.test(link.label));
    // A long list shows its first, last and nearby pages; the rest would only crowd the row.
    const near = numbered.filter(
        (link) =>
            link.page === 1 || link.page === page.last_page || Math.abs((link.page ?? 0) - page.current_page) <= 1,
    );

    return (
        <div className="flex flex-wrap items-center justify-between gap-3 px-1 pt-4 text-sm text-muted-foreground">
            <p>
                {page.from}–{page.to} dari {page.total} {noun}
            </p>
            {page.last_page > 1 && (
                <Pagination className="mx-0 w-auto">
                    <PaginationContent>
                        <PaginationItem>
                            {page.prev_page_url ? (
                                <PaginationPrevious
                                    text="Sebelumnya"
                                    aria-label="Halaman sebelumnya"
                                    href={page.prev_page_url}
                                    onClick={(event) => visit(event, page.prev_page_url)}
                                />
                            ) : (
                                <Button variant="ghost" disabled>
                                    Sebelumnya
                                </Button>
                            )}
                        </PaginationItem>
                        {near.map((link) => (
                            <PaginationItem key={link.page}>
                                <PaginationLink
                                    href={link.url ?? '#'}
                                    isActive={link.active}
                                    aria-label={`Halaman ${link.page}`}
                                    onClick={(event) => visit(event, link.url)}
                                >
                                    {link.page}
                                </PaginationLink>
                            </PaginationItem>
                        ))}
                        <PaginationItem>
                            {page.next_page_url ? (
                                <PaginationNext
                                    text="Berikutnya"
                                    aria-label="Halaman berikutnya"
                                    href={page.next_page_url}
                                    onClick={(event) => visit(event, page.next_page_url)}
                                />
                            ) : (
                                <Button variant="ghost" disabled>
                                    Berikutnya
                                </Button>
                            )}
                        </PaginationItem>
                    </PaginationContent>
                </Pagination>
            )}
        </div>
    );
}

function visit(event: React.MouseEvent, url: string | null) {
    event.preventDefault();
    if (url) {
        router.visit(url, { preserveScroll: true, preserveState: true });
    }
}
