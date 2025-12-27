import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [react()],
  
  // 清除控制台
  clearScreen: false,
  
  // Tauri 开发服务器配置
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      // 忽略 src-tauri 目录
      ignored: ['**/src-tauri/**'],
    },
  },
  
  // 环境变量前缀
  envPrefix: ['VITE_', 'TAURI_'],
  
  build: {
    // Tauri 在 Windows 上使用 Chromium，在 macOS/Linux 上使用 WebKit
    target: process.env.TAURI_PLATFORM === 'windows' ? 'chrome105' : 'safari13',
    
    // 不 minify 以便于调试，生产版本构建时会被覆盖
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
    
    // 生成 sourcemap 用于调试
    sourcemap: !!process.env.TAURI_DEBUG,
  },
});
