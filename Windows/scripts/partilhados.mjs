// Copia para o projeto do Windows o que partilha com a app do Mac:
//   Web/                                          -> Windows/public/web/ (com a ponte e o estilo do Windows ao lado)
//   Apontamentos/Resources/prompt_sistema_default.md -> Windows/nucleo/gerado/
// Os caminhos resolvem-se a partir deste ficheiro, não da pasta de trabalho. Um argumento é outra pasta no lugar de Windows/
// (os testes: apagar a que está a ser usada estragava os que leem dela ao mesmo tempo), e um segundo outro repositório.
//
// Os textos escrevem-se sempre com LF: o git no Windows tira-os do repositório com CRLF, e o prompt que vai para o Claude, e a
// página, têm de ser iguais aos do Mac. O resto (as letras do KaTeX) copia-se byte por byte.
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const destino = process.argv[2] ?? windows;
const repo = process.argv[3] ?? join(windows, "..");

const eTexto = (ficheiro) => /\.(?:html|css|js|md|json|txt|svg)$|(?:^|[\\/-])LICENSE(?:-[^\\/]*)?$/.test(ficheiro);
const lerTexto = (ficheiro) => readFileSync(ficheiro, "utf8").replaceAll("\r\n", "\n");
function copiar(de, para) {
  mkdirSync(dirname(para), { recursive: true });
  writeFileSync(para, eTexto(de) ? lerTexto(de) : readFileSync(de));
}

// Apaga o destino antes de copiar, para não ficarem ficheiros que já não existem na origem.
const webDestino = join(destino, "public", "web");
rmSync(webDestino, { recursive: true, force: true });
for (const f of readdirSync(join(repo, "Web"), { recursive: true, withFileTypes: true })) {
  if (!f.isFile() || f.name === ".DS_Store") continue;
  const de = join(f.parentPath, f.name);
  copiar(de, join(webDestino, relative(join(repo, "Web"), de)));
}

// A `notas.html` é a `notes.html` do Mac com a CSP, a ponte antes de qualquer outro script e o estilo do Windows por cima.
// Vai na própria página para valer também no `npm run dev`; na app vai ainda no cabeçalho (ver `src-tauri/src/esquema.rs`).
const CSP_DAS_NOTAS = [
  "default-src 'none'", "script-src 'self'",
  // O KaTeX e o Mermaid escrevem estilos nos elementos.
  "style-src 'self' 'unsafe-inline'", "font-src 'self'", "img-src 'self' data: http://recap-aula.localhost recap-aula:",
  "connect-src 'none'", "frame-src 'none'", "worker-src 'none'", "object-src 'none'", "base-uri 'none'", "form-action 'none'",
].join("; ");
const nossos = join(repo, "Windows", "src", "notas");
copiar(join(nossos, "pagina.js"), join(webDestino, "ponte.js"));
copiar(join(nossos, "html.js"), join(webDestino, "html.js"));
copiar(join(nossos, "blocos.js"), join(webDestino, "blocos.js"));
copiar(join(nossos, "conversa.js"), join(webDestino, "conversa.js"));
copiar(join(nossos, "pagina.css"), join(webDestino, "notas.css"));
const trocar = (html, antes, depois) => {
  if (html.split(antes).length !== 2) throw new Error(`Web/notes.html mudou: esperava uma vez "${antes}"`);
  return html.replace(antes, depois);
};
let notas = lerTexto(join(repo, "Web", "notes.html"));
notas = trocar(notas, '<meta charset="utf-8">', `<meta charset="utf-8">\n<meta http-equiv="Content-Security-Policy" content="${CSP_DAS_NOTAS}">\n<script src="ponte.js"></script>\n<script src="html.js"></script>\n<script src="blocos.js"></script>\n<script src="conversa.js"></script>`);
notas = trocar(notas, '<link rel="stylesheet" href="notes.css">', '<link rel="stylesheet" href="notes.css">\n<link rel="stylesheet" href="notas.css">');
writeFileSync(join(webDestino, "notas.html"), notas);

const geradoDestino = join(destino, "nucleo", "gerado");
rmSync(geradoDestino, { recursive: true, force: true });
copiar(join(repo, "Apontamentos", "Resources", "prompt_sistema_default.md"), join(geradoDestino, "prompt_sistema_default.md"));
