import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

/** The host of the engine. `RS_CAM_HOST` replaces it. */
const host = process.env['RS_CAM_HOST'] ?? 'http://127.0.0.1:8770';

export default defineConfig({
  plugins: [react()],
  server: {
    host: '127.0.0.1',
    port: 8771,
    proxy: { '/api': host, '/mcp': host },
  },
  build: { target: 'es2022', chunkSizeWarningLimit: 1200 },
});
