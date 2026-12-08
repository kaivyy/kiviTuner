import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes('/node_modules/lucide-react/')) {
            return 'lucide-icons';
          }
          if (
            id.includes('/src/lib/xdf') ||
            id.includes('/src/lib/classifier/') ||
            id.includes('/src/lib/matrixRom') ||
            id.includes('/src/lib/equationEval') ||
            id.includes('/src/lib/ruleMatchingContract') ||
            id.includes('/src/lib/confidenceProvenanceContract') ||
            id.includes('/src/lib/memoryMapLocal') ||
            id.includes('/src/lib/pairVerifyLocal') ||
            id.includes('/src/lib/romIdentityLocal') ||
            id.includes('/src/lib/smartImport') ||
            id.includes('/src/lib/crypto/')
          ) {
            return 'ecu-domain';
          }
          return undefined;
        },
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
  },
});
