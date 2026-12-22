import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// Tauri 期望一个固定端口；端口被占用时直接失败而不是换端口，
// 否则 devUrl 与真实地址会不一致。
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // src-tauri 里有 target/（几万个文件），必须忽略。
    // payload 里的 `.*tmpdir` 是原子写在同目录留下的临时目录：
    // 不忽略的话 chokidar 会 watch 到一个已被删除的句柄，抛 EBUSY 把 dev server 打死。
    watch: { ignored: ["**/src-tauri/**", "**/*.tmpdir/**", "**/.tmp*/**"] },
  },
  build: { target: "chrome110", minify: "esbuild", sourcemap: false },
});
