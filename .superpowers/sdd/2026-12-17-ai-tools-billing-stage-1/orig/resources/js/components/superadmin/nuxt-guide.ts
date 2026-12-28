/** The snippets of the `sso-sas-nuxt` guide. `url` is this platform's own address. */

export const install = `npm install sso-sas-nuxt`;

export const module = `export default defineNuxtConfig({
    modules: ['sso-sas-nuxt'],
});`;

export const environment = (url: string) => `SSO_SAS_URL=${url}
SSO_SAS_CLIENT_ID=<Client ID dari platform>
SSO_SAS_CLIENT_SECRET=<Client secret dari platform>
SSO_SAS_APP_URL=https://aplikasi-anda.id
SSO_SAS_SECRET=<teks acak minimal 32 karakter: openssl rand -base64 32>`;

export const account = `export default defineNitroPlugin(() => {
    defineSsoAccount({
        // Wajib. Dipanggil tiap kali orang masuk, dan saat platform mengabarkan perubahan akunnya.
        async sync(identity) {
            // Cari menurut identity.sub, bukan email: email bisa berubah.
            const user = await upsertUser(identity.sub, identity.name, identity.email);

            return { userId: user.id };
        },
        // Opsional, dan harus aman dijalankan lebih dari sekali.
        async suspended(sub, suspended) {},
        async deleted(sub) {},
    });
});`;

export const handler = `export default defineEventHandler(async (event) => {
    const sso = await requireSso(event); // 401 bila tidak berhak
    const tenant = getRouterParam(event, 'tenant')!;

    // Orang ini bukan anggota tenant itu, atau tidak diberi akses ke aplikasi ini.
    if (!sso.isMember(tenant)) throw createError({ statusCode: 404 });
    if (!sso.can(tenant, 'hrms.access')) throw createError({ statusCode: 403 });

    // sso.userId      nilai yang Anda kembalikan dari sync
    // sso.tenants     semua tenant yang membuka aplikasi ini bagi orang itu
    // sso.isAdmin()   true bila level mereka di aplikasi ini "admin"
});`;

export const page = `<script setup lang="ts">
// Tamu dikirim ke platform, lalu kembali ke halaman ini.
definePageMeta({ middleware: 'sso' });

const { user, logout } = useSso();
</script>

<template>
    <p>{{ user?.name }}</p>
    <button type="button" @click="logout()">Keluar</button>
</template>`;

export const testing = `import { fetch, setup } from '@nuxt/test-utils/e2e';
import { FakePlatform } from 'sso-sas-nuxt/testing';
import { describe, expect, it } from 'vitest';

const APP = 'http://localhost:3791';
const platform = await FakePlatform.start();
platform
    .person('sub-sari', 'Sari Wijaya', 'sari@example.test')
    .approve('sub-sari'); // halaman masuk tiruan langsung menyetujui

describe('masuk lewat platform', async () => {
    await setup({ server: true, port: 3791, env: platform.env(APP) });

    // Kirim POST di tes dengan header origin: APP, seperti browser.
    it('menerima kabar bahwa seseorang keluar', async () => {
        const response = await fetch('/api/sso-sas/backchannel-logout', {
            method: 'POST',
            body: new URLSearchParams({ logout_token: await platform.logoutToken('sub-sari') }),
        });

        expect(response.status).toBe(200);
    });
});`;
