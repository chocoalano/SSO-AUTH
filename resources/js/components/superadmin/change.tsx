import { router } from '@inertiajs/react';
import type { LucideIcon } from 'lucide-react';
import { ShieldCheck } from 'lucide-react';
import type { ComponentProps, ReactNode } from 'react';
import { useState } from 'react';

import { Notice } from '@/components/notice';
import type { Admin } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { InputOTP, InputOTPGroup, InputOTPSeparator, InputOTPSlot } from '@/components/ui/input-otp';
import { Spinner } from '@/components/ui/spinner';
import { Textarea } from '@/components/ui/textarea';

type Method = 'post' | 'put' | 'delete';
type Payload = Record<string, string | number | boolean | string[] | Record<string, string>>;
type Errors = Record<string, string>;

/** Sends one change to the server with its reason, and says what went wrong. */
export function useChange() {
    const [processing, setProcessing] = useState(false);
    const [errors, setErrors] = useState<Errors>({});

    const send = (method: Method, url: string, data: Payload, onDone?: () => void) => {
        setProcessing(true);
        setErrors({});
        router.visit(url, {
            method,
            data,
            preserveScroll: true,
            preserveState: 'errors',
            onError: setErrors,
            onSuccess: () => onDone?.(),
            onFinish: () => setProcessing(false),
        });
    };

    return { send, processing, errors, clear: () => setErrors({}) };
}

interface ReasonProps {
    admin: Admin;
    reason: string;
    onReason: (value: string) => void;
    code: string;
    onCode: (value: string) => void;
    errors: Errors;
    /** The error keys the form shows next to its own fields. */
    shown?: string[];
    autoFocus?: boolean;
    /** The server wants a new code even within the quarter hour. */
    everyTime?: boolean;
    /** How long the reason may be, when the change asks for more than the usual 5 to 255 characters. */
    reasonLength?: [number, number];
}

/** Why the change is made, and the authenticator code if the last proof has run out. */
export function ReasonFields({
    admin,
    reason,
    onReason,
    code,
    onCode,
    errors,
    shown = [],
    autoFocus,
    everyTime,
    reasonLength = [5, 255],
}: ReasonProps) {
    const other = Object.entries(errors).filter(([key]) => !['reason', 'code', ...shown].includes(key));

    return (
        <FieldGroup className="gap-4">
            {other.map(([key, message]) => (
                <Notice key={key} tone="danger">
                    {message}
                </Notice>
            ))}
            <Field data-invalid={errors.reason ? true : undefined} className="gap-2">
                <FieldLabel htmlFor="reason">Alasan</FieldLabel>
                <Textarea
                    id="reason"
                    name="reason"
                    rows={3}
                    value={reason}
                    onChange={(event) => onReason(event.target.value)}
                    aria-invalid={errors.reason ? true : undefined}
                    autoFocus={autoFocus}
                    placeholder="Mengapa perubahan ini dilakukan?"
                    maxLength={reasonLength[1]}
                />
                <FieldDescription>
                    Dicatat di jejak audit bersama nama Anda. {reasonLength[0]}–{reasonLength[1]} karakter.
                </FieldDescription>
                {errors.reason && <FieldError>{errors.reason}</FieldError>}
            </Field>
            {(everyTime || !admin.confirmed) && (
                <Field data-invalid={errors.code ? true : undefined} className="gap-2">
                    <FieldLabel htmlFor="code">Kode authenticator</FieldLabel>
                    <InputOTP id="code" maxLength={6} value={code} onChange={onCode} aria-invalid={!!errors.code}>
                        <InputOTPGroup>
                            <InputOTPSlot index={0} />
                            <InputOTPSlot index={1} />
                            <InputOTPSlot index={2} />
                        </InputOTPGroup>
                        <InputOTPSeparator />
                        <InputOTPGroup>
                            <InputOTPSlot index={3} />
                            <InputOTPSlot index={4} />
                            <InputOTPSlot index={5} />
                        </InputOTPGroup>
                    </InputOTP>
                    <FieldDescription>
                        {everyTime
                            ? 'Selalu diminta untuk tindakan ini. Pakai kode yang belum pernah dipakai.'
                            : 'Sekali dalam 15 menit. Setelah itu perubahan berikutnya tidak meminta kode lagi.'}
                    </FieldDescription>
                    {errors.code && <FieldError>{errors.code}</FieldError>}
                </Field>
            )}
        </FieldGroup>
    );
}

/** The fields to send along with the change. */
export const proof = (reason: string, code: string) => ({ reason, ...(code ? { code } : {}) });

export const canSend = (admin: Admin, reason: string, code: string, everyTime = false, shortest = 5) =>
    reason.trim().length >= shortest && ((admin.confirmed && !everyTime) || code.length === 6);

interface DialogProps {
    admin: Admin;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    title: string;
    description: ReactNode;
    action: string;
    method: Method;
    url: string;
    data?: Payload;
    destructive?: boolean;
    /** False while the extra fields are not filled in well enough to send. */
    ready?: boolean;
    everyTime?: boolean;
    reasonLength?: [number, number];
    /** More fields above the reason. */
    children?: ReactNode;
}

/** A change that needs only a reason: one dialog, the reason, and the code when due. */
export function ChangeDialog({
    admin,
    open,
    onOpenChange,
    title,
    description,
    action,
    method,
    url,
    data = {},
    destructive,
    ready = true,
    everyTime,
    reasonLength,
    children,
}: DialogProps) {
    const { send, processing, errors, clear } = useChange();
    const [reason, setReason] = useState('');
    const [code, setCode] = useState('');

    const close = (next: boolean) => {
        if (!next) {
            setReason('');
            setCode('');
            clear();
        }
        onOpenChange(next);
    };

    return (
        <Dialog open={open} onOpenChange={close}>
            <DialogContent className="sm:max-w-md">
                <form
                    noValidate
                    onSubmit={(event) => {
                        event.preventDefault();
                        send(method, url, { ...data, ...proof(reason, code) }, () => close(false));
                    }}
                    className="grid gap-5"
                >
                    <DialogHeader>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogDescription>{description}</DialogDescription>
                    </DialogHeader>
                    {children}
                    <ReasonFields
                        admin={admin}
                        reason={reason}
                        onReason={setReason}
                        code={code}
                        onCode={setCode}
                        errors={errors}
                        autoFocus
                        everyTime={everyTime}
                        reasonLength={reasonLength}
                    />
                    <DialogFooter>
                        <Button type="button" variant="outline" onClick={() => close(false)}>
                            Batal
                        </Button>
                        <Button
                            type="submit"
                            variant={destructive ? 'destructive' : 'default'}
                            disabled={
                                processing || !ready || !canSend(admin, reason, code, everyTime, reasonLength?.[0])
                            }
                        >
                            {processing ? <Spinner /> : <ShieldCheck />}
                            {action}
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

type ButtonProps = Omit<ComponentProps<typeof Button>, 'onClick' | 'title'>;

interface ActionProps extends Omit<DialogProps, 'open' | 'onOpenChange' | 'action'> {
    label: string;
    icon?: LucideIcon;
    /** What the confirm button says, when it differs from the label. */
    action?: string;
    button?: ButtonProps;
}

/** A button that opens the dialog for one change. */
export function Change({ label, icon: Icon, action, button, ...dialog }: ActionProps) {
    const [open, setOpen] = useState(false);

    return (
        <>
            <Button
                variant={dialog.destructive ? 'destructive' : 'outline'}
                size="sm"
                {...button}
                onClick={() => setOpen(true)}
            >
                {Icon && <Icon />}
                {label}
            </Button>
            <ChangeDialog {...dialog} action={action ?? label} open={open} onOpenChange={setOpen} />
        </>
    );
}
