import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';

// GitHub Pages 部署在 /<仓库名>/ 下，用相对路径最省事
export default defineConfig({
  base: './',
  plugins: [preact()],
  build: { target: 'es2022', chunkSizeWarningLimit: 800 },
});
