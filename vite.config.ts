import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
export default defineConfig({
  plugins: [react()],
  server: { port: 1420, strictPort: true },
  clearScreen: false,
  // O aviso de sessão remota é uma janela própria, com a página dela.
  build: { rollupOptions: { input: ['index.html', 'indicator.html'] } },
});
