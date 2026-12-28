import { Check, Copy } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';

export function CopyButton({ text, label }: { text: string; label: string }) {
    const [copied, setCopied] = useState(false);

    return (
        <Button
            variant="ghost"
            size="icon-xs"
            aria-label={copied ? 'Tersalin' : label}
            onClick={() =>
                void navigator.clipboard?.writeText(text).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 2000);
                })
            }
        >
            {copied ? <Check className="text-emerald-600 dark:text-emerald-500" /> : <Copy />}
        </Button>
    );
}
