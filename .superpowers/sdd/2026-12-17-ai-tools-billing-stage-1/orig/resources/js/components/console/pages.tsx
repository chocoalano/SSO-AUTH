import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

const sizes = [10, 25, 50];

/** One page of a list at a time. `reset` goes back to the first page when the filter changes. */
export function usePages<T>(items: T[]) {
    const [size, setSize] = useState(sizes[0]!);
    const [chosen, setPage] = useState(0);
    const count = Math.max(1, Math.ceil(items.length / size));
    const page = Math.min(chosen, count - 1);

    return {
        shown: items.slice(page * size, (page + 1) * size),
        reset: () => setPage(0),
        controls: { page, count, size, total: items.length, setPage, setSize },
    };
}

/** The footer of shadcn's dashboard table. A list that fits one small page needs none. */
export function Pagination({ page, count, size, total, setPage, setSize }: ReturnType<typeof usePages>['controls']) {
    if (total <= sizes[0]!) {
        return null;
    }

    return (
        <div className="mt-4 flex flex-wrap items-center justify-end gap-x-8 gap-y-3 px-1 text-sm">
            <p className="mr-auto text-muted-foreground">{total} baris</p>
            <div className="flex items-center gap-2 font-medium">
                Baris per halaman
                <Select
                    value={String(size)}
                    onValueChange={(value) => {
                        setSize(Number(value));
                        setPage(0);
                    }}
                >
                    <SelectTrigger size="sm" aria-label="Baris per halaman" className="w-20">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent side="top">
                        {sizes.map((option) => (
                            <SelectItem key={option} value={String(option)}>
                                {option}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>
            <p className="font-medium">
                Halaman {page + 1} dari {count}
            </p>
            <div className="flex gap-2">
                <Button
                    variant="outline"
                    size="icon-sm"
                    aria-label="Halaman sebelumnya"
                    disabled={page === 0}
                    onClick={() => setPage(page - 1)}
                >
                    <ChevronLeft />
                </Button>
                <Button
                    variant="outline"
                    size="icon-sm"
                    aria-label="Halaman berikutnya"
                    disabled={page === count - 1}
                    onClick={() => setPage(page + 1)}
                >
                    <ChevronRight />
                </Button>
            </div>
        </div>
    );
}
