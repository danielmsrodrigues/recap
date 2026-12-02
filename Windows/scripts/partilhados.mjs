// Copia para o projeto do Windows o que partilha com a app do Mac:
//   Web/                                          -> Windows/public/web/
//   Apontamentos/Resources/prompt_sistema_default.md -> Windows/nucleo/gerado/
// Os caminhos resolvem-se a partir deste ficheiro, não da pasta de trabalho.
import { cpSync, copyFileSync, mkdirSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(windows, "..");

// Apaga o destino antes de copiar, para não ficarem ficheiros que já não existem na origem.
const webDestino = join(windows, "public", "web");
rmSync(webDestino, { recursive: true, force: true });
cpSync(join(repo, "Web"), webDestino, { recursive: true });

const geradoDestino = join(windows, "nucleo", "gerado");
rmSync(geradoDestino, { recursive: true, force: true });
mkdirSync(geradoDestino, { recursive: true });
copyFileSync(
  join(repo, "Apontamentos", "Resources", "prompt_sistema_default.md"),
  join(geradoDestino, "prompt_sistema_default.md"),
);
