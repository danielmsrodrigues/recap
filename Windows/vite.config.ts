import { defineConfig } from "vitest/config";

// O Tauri espera uma porta fixa (1440; a 1420 é a do Facet) e não pode ver o ecrã limpo.
export default defineConfig({
  clearScreen: false,
  server: { port: 1440, strictPort: true },
  build: { target: "es2022" },
  // As máquinas do GitHub são lentas: os testes que desenham centenas de blocos passam dos 5 s de origem.
  test: { testTimeout: 60_000 },
});
