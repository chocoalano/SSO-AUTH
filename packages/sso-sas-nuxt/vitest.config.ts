import { defineConfig } from 'vitest/config';

export default defineConfig({
    test: {
        include: ['test/**/*.test.ts'],
        testTimeout: 30_000,
        hookTimeout: 180_000,
        // The end-to-end files share one port and one build folder.
        fileParallelism: false,
    },
});
