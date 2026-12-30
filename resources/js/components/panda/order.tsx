import { Link } from '@inertiajs/react';

import { invoiceStatuses, rupiah } from '@/components/console/money';
import type { InvoiceStatus } from '@/components/console/money';
import { shortDate } from '@/components/console/time';
import { StatusBadge } from '@/components/status-badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';

export type Review = 'mismatched' | 'duplicate' | 'changed' | 'revoked' | 'refunding' | 'reversed';

export interface Order {
    number: string;
    licenseId: number | null;
    description: string;
    domain: string | null;
    buyerName: string;
    buyerEmail: string;
    amount: number;
    status: InvoiceStatus;
    /** What Midtrans has sent back to the buyer so far. */
    returnedAmount: number;
    /** Why the money was not applied, until the seller has looked at it. */
    review: Review | null;
    sandbox: boolean;
    payable: boolean;
    payableUntil: string;
    paymentType: string | null;
    paidAt: string | null;
    createdAt: string;
}

export function OrderBadge({ order, className }: { order: Order; className?: string }) {
    if (order.review && order.status !== 'refunded') {
        return (
            <StatusBadge tone="warning" className={className}>
                Sedang diperiksa
            </StatusBadge>
        );
    }

    const { label, tone } = invoiceStatuses[order.status === 'pending' && !order.payable ? 'expired' : order.status];

    return (
        <StatusBadge tone={tone} className={className}>
            {label}
        </StatusBadge>
    );
}

export function OrderTable({ orders }: { orders: Order[] }) {
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Untuk</TableHead>
                    <TableHead className="max-sm:hidden">Tanggal</TableHead>
                    <TableHead className="text-right">Jumlah</TableHead>
                    <TableHead className="max-sm:hidden">Status</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {orders.map((order) => (
                    <TableRow key={order.number}>
                        <TableCell className="max-sm:whitespace-normal">
                            <Link
                                href={`/panda-panel/orders/${order.number}`}
                                className="font-medium underline-offset-4 hover:underline"
                            >
                                {order.description}
                            </Link>
                            <span className="block text-xs text-muted-foreground max-sm:break-all">{order.number}</span>
                        </TableCell>
                        <TableCell className="max-sm:hidden">{shortDate(order.createdAt)}</TableCell>
                        <TableCell className="text-right font-semibold tabular-nums">
                            {rupiah(order.amount)}
                            <OrderBadge order={order} className="mt-1 ml-auto flex w-fit sm:hidden" />
                        </TableCell>
                        <TableCell className="max-sm:hidden">
                            <OrderBadge order={order} />
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}
