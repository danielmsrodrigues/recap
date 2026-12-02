// Copia para o projeto do Windows o que partilha com a app do Mac:
//   Web/                                          -> Windows/public/web/ (com a ponte e o estilo do Windows ao lado)
//   Apontamentos/Resources/prompt_sistema_default.md -> Windows/nucleo/gerado/
// Os caminhos resolvem-se a partir deste ficheiro, não da pasta de trabalho. Um argumento é outra pasta no lugar de Windows/
// (os testes: apagar a que está a ser usada estragava os que leem dela ao mesmo tempo).
import { cpSync, copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(windows, "..");
const destino = process.argv[2] ?? windows;

// Apaga o destino antes de copiar, para não ficarem ficheiros que já não existem na origem.
const webDestino = join(destino, "public", "web");
rmSync(webDestino, { recursive: true, force: true });
cpSync(join(repo, "Web"), webDestino, { recursive: true });

// A `notas.html` é a `notes.html` do Mac com a CSP, a ponte antes de qualquer outro script e o estilo do Windows por cima.
// Vai na própria página para valer também no `npm run dev`; na app vai ainda no cabeçalho (ver `src-tauri/src/esquema.rs`).
const CSP_DAS_NOTAS = [
  "default-src 'none'", "script-src 'self'",
  // O KaTeX e o Mermaid escrevem estilos nos elementos.
  "style-src 'self' 'unsafe-inline'", "font-src 'self'", "img-src 'self' data: http://recap-aula.localhost recap-aula:",
  "connect-src 'none'", "frame-src 'none'", "worker-src 'none'", "object-src 'none'", "base-uri 'none'", "form-action 'none'",
].join("; ");
copyFileSync(join(windows, "src", "notas", "pagina.js"), join(webDestino, "ponte.js"));
copyFileSync(join(windows, "src", "notas", "pagina.css"), join(webDestino, "notas.css"));
const trocar = (html, antes, depois) => {
  if (html.split(antes).length !== 2) throw new Error(`Web/notes.html mudou: esperava uma vez "${antes}"`);
  return html.replace(antes, depois);
};
let notas = readFileSync(join(repo, "Web", "notes.html"), "utf8");
notas = trocar(notas, '<meta charset="utf-8">', `<meta charset="utf-8">\n<meta http-equiv="Content-Security-Policy" content="${CSP_DAS_NOTAS}">\n<script src="ponte.js"></script>`);
notas = trocar(notas, '<link rel="stylesheet" href="notes.css">', '<link rel="stylesheet" href="notes.css">\n<link rel="stylesheet" href="notas.css">');
writeFileSync(join(webDestino, "notas.html"), notas);

const geradoDestino = join(destino, "nucleo", "gerado");
rmSync(geradoDestino, { recursive: true, force: true });
mkdirSync(geradoDestino, { recursive: true });
copyFileSync(
  join(repo, "Apontamentos", "Resources", "prompt_sistema_default.md"),
  join(geradoDestino, "prompt_sistema_default.md"),
);
