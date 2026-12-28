import { cn } from 'cn';
import { Lock } from 'lucide-react';

interface Props {
    src: string;
    darkSrc: string;
    alt: string;
    address: string;
    className?: string;
    eager?: boolean;
    height?: number;
    /** Phones show a crop, large enough to read, instead of the whole window shrunk. */
    crop?: string;
}

/** A real screen of the product, in a window so nobody takes it for a drawing. */
export default function BrowserFrame({
    src,
    darkSrc,
    alt,
    address,
    className,
    eager = false,
    height = 1200,
    crop = 'max-sm:object-[88%_top]',
}: Props) {
    return (
        <figure className={cn('overflow-hidden rounded-xl border bg-background shadow-2xl', className)}>
            <figcaption className="flex items-center gap-3 border-b bg-muted px-4 py-2.5">
                <span aria-hidden className="flex gap-1.5">
                    <span className="size-2.5 rounded-full bg-input" />
                    <span className="size-2.5 rounded-full bg-input" />
                    <span className="size-2.5 rounded-full bg-input" />
                </span>
                <span className="flex min-w-0 items-center gap-1.5 rounded-md bg-background px-3 py-1 text-xs text-muted-foreground">
                    <Lock aria-hidden className="size-3 shrink-0" />
                    <span className="truncate">{address}</span>
                </span>
            </figcaption>
            {/* A lazy picture that is not displayed is never downloaded, so only one theme's loads. */}
            {[
                [src, 'block dark:hidden'],
                [darkSrc, 'hidden dark:block'],
            ].map(([source, shown]) => (
                <img
                    key={shown}
                    src={source}
                    width={1920}
                    height={height}
                    alt={alt}
                    loading={eager ? 'eager' : 'lazy'}
                    className={cn('h-auto w-full max-sm:aspect-[6/5] max-sm:object-cover', shown, crop)}
                />
            ))}
        </figure>
    );
}
