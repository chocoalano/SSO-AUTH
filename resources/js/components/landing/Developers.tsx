import { Check, Copy } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useAppName } from '@/hooks/use-app-name';

const stepsFor = (appName: string) => [
    {
        key: 'daftar',
        title: 'Daftarkan aplikasi',
        note: `Pengelola ${appName} membuat client_id dan secret untuk aplikasi Anda.`,
        code: `cargo run -- sso:client "HRMS" \\
  --redirect https://hrms.perusahaan.id/callback \\
  --logout-redirect https://hrms.perusahaan.id/`,
    },
    {
        key: 'arahkan',
        title: 'Arahkan pengguna',
        note: 'OAuth 2.0 authorization code dengan PKCE. Alamat kembali harus sama persis.',
        code: `GET /oauth/authorize
  ?response_type=code
  &client_id=CLIENT_ID
  &redirect_uri=https://hrms.perusahaan.id/callback
  &state=STATE
  &code_challenge=CHALLENGE
  &code_challenge_method=S256`,
    },
    {
        key: 'tukar',
        title: 'Tukar kode',
        note: 'Dari server aplikasi, dalam 60 detik. Kode hanya sekali pakai.',
        code: `POST /api/oauth/token

grant_type=authorization_code
client_id=CLIENT_ID
client_secret=CLIENT_SECRET
redirect_uri=https://hrms.perusahaan.id/callback
code=CODE
code_verifier=VERIFIER`,
    },
    {
        key: 'identitas',
        title: 'Ambil identitas',
        note: 'Panggil ulang tiap 60 detik agar logout dan penangguhan ikut berlaku.',
        code: `GET /api/oauth/userinfo
Authorization: Bearer ACCESS_TOKEN

{
  "sub": "0f7c1b9e-…",
  "name": "Budi Santoso",
  "email": "budi@contoh.co.id",
  "email_verified": true
}`,
    },
];

function CopyButton({ text }: { text: string }) {
    const [copied, setCopied] = useState(false);

    return (
        <Button
            variant="ghost"
            size="sm"
            className="text-muted-foreground"
            onClick={() =>
                void navigator.clipboard?.writeText(text).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 2000);
                })
            }
        >
            {copied ? <Check /> : <Copy />}
            {copied ? 'Tersalin' : 'Salin'}
        </Button>
    );
}

export default function Developers() {
    const steps = stepsFor(useAppName());

    return (
        <Tabs defaultValue="daftar" className="mt-10 min-w-0 gap-4">
            <TabsList className="h-auto! max-w-full flex-wrap justify-start">
                {steps.map((step) => (
                    <TabsTrigger key={step.key} value={step.key} className="h-8 flex-none px-3">
                        {step.title}
                    </TabsTrigger>
                ))}
            </TabsList>
            {steps.map((step) => (
                <TabsContent key={step.key} value={step.key} className="min-w-0">
                    <p className="mb-3 text-muted-foreground">{step.note}</p>
                    <div className="overflow-hidden rounded-xl border bg-card/60">
                        <div className="flex justify-end border-b px-2 py-1.5">
                            <CopyButton text={step.code} />
                        </div>
                        <pre className="min-h-64 overflow-x-auto p-5 text-sm leading-7">
                            <code>{step.code}</code>
                        </pre>
                    </div>
                </TabsContent>
            ))}
        </Tabs>
    );
}
