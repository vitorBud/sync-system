import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { texts } from './scripts/texts.mjs';
export default defineConfig({
  plugins: [texts(), react()],
  server: { port: 1420, strictPort: true },
  clearScreen: false,
  // O aviso de sessão remota é uma janela própria, com a página dela.
  build: {
    rollupOptions: { input: ['index.html', 'indicator.html'] },
    // A política de conteúdo só aceita fontes que são arquivos do aplicativo.
    assetsInlineLimit: path => path.endsWith('.woff2') ? false : undefined,
  },
});
