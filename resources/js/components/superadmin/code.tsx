import { cn } from 'cn';

import { CopyButton } from '@/components/console/copy-button';

/** A snippet to copy, with the file it belongs in. */
export function CodeBlock({ file, code, className }: { file?: string; code: string; className?: string }) {
    return (
        <figure className={cn('min-w-0 overflow-hidden rounded-lg border bg-muted/40', className)}>
            <figcaption className="flex h-9 items-center justify-between gap-2 border-b bg-muted/60 pr-1.5 pl-3">
                <span className="truncate font-mono text-xs text-muted-foreground">{file ?? 'Salin'}</span>
                <CopyButton text={code} label={`Salin ${file ?? 'kode'}`} />
            </figcaption>
            <pre className="overflow-x-auto p-3 font-mono text-xs leading-relaxed">
                <code>{code}</code>
            </pre>
        </figure>
    );
}

/** A value to copy: an address, a name, a setting. */
export function Snippet({ value, label }: { value: string; label: string }) {
    return (
        <span className="inline-flex max-w-full items-center gap-1 rounded-md border bg-muted/40 py-0.5 pr-0.5 pl-2">
            <code className="min-w-0 truncate font-mono text-xs">{value}</code>
            <CopyButton text={value} label={label} />
        </span>
    );
}

/** One step of a procedure, numbered, with a line down to the next. */
export function Step({
    number,
    title,
    last,
    children,
}: {
    number: number;
    title: string;
    last?: boolean;
    children: React.ReactNode;
}) {
    return (
        <li className="relative flex gap-4 pb-8 last:pb-0">
            {!last && <span aria-hidden className="absolute top-8 bottom-0 left-3.5 w-px bg-border" />}
            <span className="relative flex size-7 shrink-0 items-center justify-center rounded-full border bg-background text-xs font-semibold tabular-nums">
                {number}
            </span>
            <div className="grid min-w-0 flex-1 gap-3">
                <h3 className="pt-0.5 leading-tight font-medium">{title}</h3>
                {children}
            </div>
        </li>
    );
}
