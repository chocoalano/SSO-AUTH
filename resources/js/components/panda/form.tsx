import { Form } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { useState } from 'react';

import { rupiah } from '@/components/console/money';
import { SubmitButton } from '@/components/fields';
import { Notice } from '@/components/notice';
import { EDITIONS } from '@/components/panda/license';
import type { Edition, Shop } from '@/components/panda/license';
import { linkClass } from '@/components/text-link';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import {
    Field,
    FieldContent,
    FieldDescription,
    FieldError,
    FieldLabel,
    FieldLegend,
    FieldSet,
    FieldTitle,
} from '@/components/ui/field';
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group';

type Fields = Record<string, string>;
type Transform = (data: Fields) => Record<string, string | number | boolean>;

/** An order as the server reads it: with numbers and a yes or no, where inputs only hold text. */
export const asOrder: Transform = (data) => ({
    ...data,
    ...(data.months ? { months: Number(data.months) } : {}),
    terms: Number(data.terms),
    accepted: data.accepted === 'on',
});

export function EditionField({
    prices,
    edition,
    onEdition,
    error,
}: {
    prices: Shop['prices'];
    edition: Edition | '';
    onEdition: (edition: Edition) => void;
    error?: string;
}) {
    return (
        <FieldSet className="gap-2" data-invalid={error ? true : undefined}>
            <FieldLegend variant="label" className="mb-2">
                Varian
            </FieldLegend>
            <RadioGroup
                name="edition"
                value={edition}
                onValueChange={(value) => onEdition(value as Edition)}
                className="sm:grid-cols-2"
            >
                {(Object.keys(EDITIONS) as Edition[]).map((value) => (
                    <FieldLabel key={value} htmlFor={`edition-${value}`}>
                        <Field orientation="horizontal" className="h-full items-start">
                            <FieldContent>
                                <FieldTitle>{EDITIONS[value].label}</FieldTitle>
                                <p className="font-semibold tabular-nums">
                                    {rupiah(prices[value])}{' '}
                                    <span className="font-normal text-muted-foreground">/ bulan</span>
                                </p>
                                <FieldDescription>{EDITIONS[value].hint}</FieldDescription>
                            </FieldContent>
                            <RadioGroupItem
                                value={value}
                                id={`edition-${value}`}
                                aria-invalid={error ? true : undefined}
                            />
                        </Field>
                    </FieldLabel>
                ))}
            </RadioGroup>
            {error && <FieldError>{error}</FieldError>}
        </FieldSet>
    );
}

/** The terms, which every order is agreed to anew. */
export function TermsField({ terms, error }: { terms: number; error?: string }) {
    return (
        <div className="grid gap-2">
            <input type="hidden" name="terms" value={terms} />
            <Field orientation="horizontal" data-invalid={error ? true : undefined}>
                <Checkbox id="accepted" name="accepted" aria-invalid={error ? true : undefined} />
                <FieldLabel htmlFor="accepted" className="inline font-normal">
                    Saya sudah membaca dan menyetujui{' '}
                    <a href="/panda-panel/terms" target="_blank" rel="noreferrer" className={linkClass}>
                        syarat dan ketentuan
                    </a>
                    .
                </FieldLabel>
            </Field>
            {error && <FieldError>{error}</FieldError>}
        </div>
    );
}

export function Total({ amount }: { amount: number | null }) {
    return (
        <p className="flex items-baseline justify-between gap-3 border-t pt-4">
            <span className="text-sm text-muted-foreground">Total</span>
            <span className="text-xl font-semibold tabular-nums">{amount === null ? '–' : rupiah(amount)}</span>
        </p>
    );
}

interface FormDialogProps {
    trigger: ReactNode;
    title: string;
    description: ReactNode;
    action: string;
    method?: 'post' | 'put';
    transform?: Transform;
    submit: string;
    destructive?: boolean;
    /** The fields, given what the server said about them. */
    children: (errors: Partial<Fields>) => ReactNode;
}

/** A button's dialog with a form in it, which is empty again the next time it opens. */
export function FormDialog({
    trigger,
    title,
    description,
    action,
    method = 'post',
    transform = (data) => data,
    submit,
    destructive,
    children,
}: FormDialogProps) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>{trigger}</DialogTrigger>
            <DialogContent className="max-h-[calc(100svh-2rem)] overflow-y-auto">
                <DialogHeader>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogDescription>{description}</DialogDescription>
                </DialogHeader>
                <Form
                    action={action}
                    method={method}
                    transform={transform}
                    noValidate
                    resetOnError={['current_password']}
                    onSuccess={() => setOpen(false)}
                    options={{ preserveScroll: true }}
                    className="grid gap-5"
                >
                    {({ errors, processing }) => (
                        <>
                            {/* About the license or its orders rather than one of the fields. */}
                            {(errors.order || errors.refund) && (
                                <Notice tone="danger">{errors.order ?? errors.refund}</Notice>
                            )}
                            {children(errors)}
                            <DialogFooter>
                                <DialogClose asChild>
                                    <Button type="button" variant="ghost">
                                        Batal
                                    </Button>
                                </DialogClose>
                                <SubmitButton
                                    processing={processing}
                                    size="default"
                                    variant={destructive ? 'destructive' : 'default'}
                                >
                                    {submit}
                                </SubmitButton>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
