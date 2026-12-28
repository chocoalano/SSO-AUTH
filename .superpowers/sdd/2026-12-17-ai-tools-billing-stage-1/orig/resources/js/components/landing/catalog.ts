export type GroupKey = 'fondasi' | 'operasional' | 'penjualan';

/** One application of the server's catalog. */
export interface BusinessApp {
    code: string;
    area: string;
    summary: string;
    group: GroupKey;
    requires: string[];
}

export const groups: { key: GroupKey; title: string; note: string }[] = [
    {
        key: 'fondasi',
        title: 'Fondasi',
        note: 'Data karyawan dan pembukuan yang dipakai semua aplikasi lain.',
    },
    {
        key: 'operasional',
        title: 'Operasional',
        note: 'Layanan internal, aset, dan perawatan.',
    },
    {
        key: 'penjualan',
        title: 'Rantai pasok & penjualan',
        note: 'Dari membeli bahan sampai struk di kasir.',
    },
];

/** The chosen applications plus everything they depend on, in catalog order. */
export function withRequirements(apps: BusinessApp[], chosen: string[]): BusinessApp[] {
    const needed = new Set(
        apps.filter((app) => chosen.includes(app.code)).flatMap((app) => [app.code, ...app.requires]),
    );

    return apps.filter((app) => needed.has(app.code));
}
