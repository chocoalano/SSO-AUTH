export const rupiah = (amount: number) =>
    new Intl.NumberFormat('id-ID', { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 }).format(amount);

export const date = (value: string) =>
    new Intl.DateTimeFormat('id-ID', {
        timeZone: 'Asia/Jakarta',
        day: 'numeric',
        month: 'long',
        year: 'numeric',
    }).format(new Date(value));

export type InvoiceStatus = 'pending' | 'paid' | 'failed' | 'expired' | 'refunded';

export const invoiceStatuses = {
    pending: { label: 'Belum dibayar', tone: 'warning' },
    paid: { label: 'Lunas', tone: 'success' },
    failed: { label: 'Gagal', tone: 'danger' },
    expired: { label: 'Kedaluwarsa', tone: 'neutral' },
    refunded: { label: 'Dikembalikan', tone: 'neutral' },
} as const satisfies Record<InvoiceStatus, { label: string; tone: string }>;
