import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import { wgslVitePlugin } from '@vgpu/wgsl/loader-vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { networkInterfaces } from 'node:os';

import { defineConfig, lazyPlugins, loadEnv } from 'vite-plus';

// Browsers must reach Vite at the host they use for the app, not at 0.0.0.0. APP_URL names that host only while it is
// still an address of this computer: a stale LAN address (DHCP gave another) would point every asset at nothing.
const appUrl = new URL(loadEnv(process.env.NODE_ENV ?? 'development', process.cwd(), '').APP_URL ?? 'http://localhost');
const ownAddresses = new Set(
    Object.values(networkInterfaces())
        .flat()
        .map((entry) => entry?.address),
);
const appHost = ownAddresses.has(appUrl.hostname) ? appUrl.hostname : 'localhost';
const appOrigin = appUrl.origin;
// The app also answers on this computer's own addresses. Without their origins, a stale APP_URL blocks the scripts, and
// the login form is then sent without its CSRF token (419).
const ownOrigins = [...ownAddresses].map((address) => `http://${address}:${appUrl.port || 80}`);

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            // The Rust server uses HTTP by default.
            detectTls: false,
        }),
        inertia(),
        react(),
        tailwindcss(),
        wgslVitePlugin(),
    ]),
    server: {
        host: '0.0.0.0',
        // HRMS keeps 5173. A fixed port lets `origin` name the real address in the hot file and in the <link> CSS tag.
        port: 5174,
        strictPort: true,
        origin: `http://${appHost}:5174`,
        // Setting `origin` makes laravel-vite-plugin drop its default CORS list, so the app's own origin must be allowed here.
        cors: {
            origin: [
                appOrigin,
                ...ownOrigins,
                /^https?:\/\/(?:[^:]+\.)?localhost(?::\d+)?$/,
                /^https?:\/\/127\.0\.0\.1(?::\d+)?$/,
            ],
        },
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
