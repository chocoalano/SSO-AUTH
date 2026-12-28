// SSO-AUTH tidak memakai service worker. Berkas ini hanya ada agar peramban yang masih
// menyimpan service worker lama pada alamat ini (mis. dari aplikasi lain yang pernah
// berjalan di host dan port yang sama) memperbarui lalu mencabutnya sendiri.
self.addEventListener('install', () => {
    self.skipWaiting();
});

self.addEventListener('activate', (event) => {
    event.waitUntil(
        (async () => {
            const names = await caches.keys();
            await Promise.all(names.map((name) => caches.delete(name)));
            await self.registration.unregister();
            const windows = await self.clients.matchAll({ type: 'window' });
            windows.forEach((client) => client.navigate(client.url));
        })(),
    );
});

// Selama masih aktif, jangan mencegat apa pun: semua permintaan langsung ke jaringan.
self.addEventListener('fetch', () => {});
