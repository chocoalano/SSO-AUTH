import { Search } from 'lucide-react';

import { Input } from '@/components/ui/input';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';

interface Props {
    filters: { value: string; label: string; count?: number }[];
    filter: string;
    onFilter: (value: string) => void;
    query: string;
    onQuery: (value: string) => void;
    placeholder: string;
}

/** Filter tabs and a search box above a list. */
export function Toolbar({ filters, filter, onFilter, query, onQuery, placeholder }: Props) {
    return (
        <div className="flex flex-wrap items-center justify-between gap-3">
            <Tabs value={filter} onValueChange={onFilter} className="max-w-full">
                <TabsList className="h-auto! max-w-full flex-wrap justify-start">
                    {filters.map((item) => (
                        <TabsTrigger key={item.value} value={item.value} className="h-8 flex-none px-3">
                            {item.label}
                            {item.count !== undefined && (
                                <span className="text-xs text-muted-foreground">{item.count}</span>
                            )}
                        </TabsTrigger>
                    ))}
                </TabsList>
            </Tabs>
            <div className="relative w-full sm:w-64">
                <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input
                    value={query}
                    onChange={(event) => onQuery(event.target.value)}
                    aria-label={placeholder}
                    placeholder={placeholder}
                    className="bg-background pl-9"
                />
            </div>
        </div>
    );
}
