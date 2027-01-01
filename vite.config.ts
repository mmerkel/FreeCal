/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { configDefaults } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';

// Vite is used only for development and the build; Tauri embeds the output.
export default defineConfig({
  plugins: [svelte(), svelteTesting()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: 'safari16',
    outDir: 'dist',
    // Tauri loads the bundle from disk, so the 500 kB default (meant for
    // downloads) doesn't apply; the limit still flags a doubling in size.
    chunkSizeWarningLimit: 1000,
    // The window's CSP allows no data: images, so SVGs stay files of their
    // own, such as the Status Marks.
    assetsInlineLimit: (file) => (file.endsWith('.svg') ? false : undefined),
  },
  test: {
    environment: 'jsdom',
    // Sets jsdom up in a fraction of the time the default pool needs, and
    // still keeps the test files apart.
    pool: 'vmThreads',
    // In that pool, Node.js can't load what FullCalendar imports from
    // preact, so Vite processes both.
    server: { deps: { inline: [/fullcalendar/, /preact/] } },
    setupFiles: ['src/test/setup.ts'],
    // Agents' git worktrees hold copies of the tests, each with its own checks.
    exclude: [...configDefaults.exclude, '.claude/**'],
  },
});
