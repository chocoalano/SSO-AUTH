import { cn } from 'cn';
import { Eye, EyeOff } from 'lucide-react';
import type { ComponentProps, ReactNode } from 'react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';

type TextFieldProps = ComponentProps<typeof Input> & {
    label: string;
    name: string;
    error?: string;
    hint?: ReactNode;
};

export function TextField({ label, name, error, hint, id = name, className, ...input }: TextFieldProps) {
    return (
        <Field data-invalid={error ? true : undefined} className="gap-2">
            <FieldLabel htmlFor={id}>{label}</FieldLabel>
            <Input
                id={id}
                name={name}
                aria-invalid={error ? true : undefined}
                aria-describedby={error ? `${id}-error` : undefined}
                className={cn('h-10 read-only:bg-muted', className)}
                {...input}
            />
            {hint && <FieldDescription>{hint}</FieldDescription>}
            {error && <FieldError id={`${id}-error`}>{error}</FieldError>}
        </Field>
    );
}

export function PasswordField({ label, name, error, hint, id = name, ...input }: TextFieldProps) {
    const [visible, setVisible] = useState(false);

    return (
        <Field data-invalid={error ? true : undefined} className="gap-2">
            <FieldLabel htmlFor={id}>{label}</FieldLabel>
            <div className="relative">
                <Input
                    id={id}
                    name={name}
                    type={visible ? 'text' : 'password'}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={error ? `${id}-error` : undefined}
                    className="h-10 pr-11"
                    {...input}
                />
                <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={visible ? 'Sembunyikan password' : 'Tampilkan password'}
                    onClick={() => setVisible(!visible)}
                    className="absolute top-1 right-1 text-muted-foreground"
                >
                    {visible ? <EyeOff /> : <Eye />}
                </Button>
            </div>
            {hint && <FieldDescription>{hint}</FieldDescription>}
            {error && <FieldError id={`${id}-error`}>{error}</FieldError>}
        </Field>
    );
}

export function SubmitButton({
    processing,
    children,
    ...button
}: ComponentProps<typeof Button> & { processing: boolean }) {
    return (
        <Button type="submit" size="lg" {...button} disabled={processing || button.disabled}>
            {processing && <Spinner />}
            {children}
        </Button>
    );
}
