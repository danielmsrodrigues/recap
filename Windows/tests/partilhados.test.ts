import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(windows, "..");
const script = join(windows, "scripts", "partilhados.mjs");
const destino = mkdtempSync(join(tmpdir(), "recap-partilhados-"));
const ler = (...f: string[]) => readFileSync(join(destino, ...f), "utf8");
/** Um ficheiro do repositório, tire-o o git com os fins de linha que tirar. */
const doRepo = (...f: string[]) => readFileSync(join(repo, ...f), "utf8").replaceAll("\r\n", "\n");
const ficheiros = (pasta: string) => readdirSync(pasta, { recursive: true, encoding: "utf8" }).filter((f) => statSync(join(pasta, f)).isFile()).sort();

describe("partilhados.mjs", () => {
  afterAll(() => rmSync(destino, { recursive: true, force: true }));

  it("copia_web_e_prompt", () => {
    execFileSync(process.execPath, [script, destino]);

    expect(ler("public", "web", "notes.js") === doRepo("Web", "notes.js")).toBe(true);
    expect(ler("nucleo", "gerado", "prompt_sistema_default.md") === doRepo("Apontamentos", "Resources", "prompt_sistema_default.md")).toBe(true);
    const letra = ["Web", "katex", "fonts", "KaTeX_Main-Regular.woff2"];
    expect(readFileSync(join(destino, "public", "web", ...letra.slice(1))).equals(readFileSync(join(repo, ...letra)))).toBe(true);
  });

  it("de_um_repositorio_com_crlf_sai_exatamente_o_mesmo", () => {
    // Como o git o tira no Windows: todos os textos com CRLF, e os binários como são.
    const base = mkdtempSync(join(tmpdir(), "recap-crlf-"));
    try {
      const [outro, saida, normal] = ["repo", "saida", "normal"].map((n) => join(base, n));
      for (const p of ["Web", "Apontamentos/Resources/prompt_sistema_default.md", "Windows/src/notas"]) cpSync(join(repo, p), join(outro, p), { recursive: true });
      // Um binário com estes dois bytes seguidos não se pode tocar.
      const binario = Buffer.from([0x77, 0x0d, 0x0a, 0x00, 0xff, 0x0d, 0x0a]);
      writeFileSync(join(outro, "Web", "katex", "fonts", "teste.woff2"), binario);
      let convertidos = 0;
      for (const f of ficheiros(outro).filter((x) => !x.endsWith(".woff2"))) {
        const t = readFileSync(join(outro, f), "utf8").replaceAll("\r\n", "\n").replaceAll("\n", "\r\n");
        writeFileSync(join(outro, f), t);
        convertidos += t.includes("\r\n") ? 1 : 0;
      }
      expect(convertidos).toBeGreaterThan(12);
      execFileSync(process.execPath, [script, saida, outro]);
      execFileSync(process.execPath, [script, normal]);
      const novos = ficheiros(saida).filter((f) => !f.endsWith("teste.woff2"));
      expect(novos).toEqual(ficheiros(normal));
      for (const f of novos) expect(readFileSync(join(saida, f)).equals(readFileSync(join(normal, f))), f).toBe(true);
      for (const f of novos.filter((x) => !x.endsWith(".woff2"))) expect(readFileSync(join(saida, f), "utf8").includes("\r"), f).toBe(false);
      expect(readFileSync(join(saida, "public", "web", "katex", "fonts", "teste.woff2")).equals(binario)).toBe(true);
    } finally {
      rmSync(base, { recursive: true, force: true });
    }
  });

  it("remove_ficheiros_antigos_do_destino_e_ignora_a_pasta_de_trabalho", () => {
    const velho = join(destino, "public", "web", "velho.js");
    writeFileSync(velho, "x");

    // A partir de outra pasta de trabalho, o resultado tem de ser o mesmo.
    execFileSync(process.execPath, [script, destino], { cwd: repo });

    expect(existsSync(velho)).toBe(false);
    expect(existsSync(join(destino, "public", "web", "notes.js"))).toBe(true);
  });

  it("a_pagina_dos_apontamentos_e_a_do_mac_com_a_csp_e_a_ponte_antes_do_resto", () => {
    const html = ler("public", "web", "notas.html");
    const csp = /<meta http-equiv="Content-Security-Policy" content="([^"]+)">/.exec(html)![1];
    const regras = new Map(csp.split("; ").map((r) => [r.split(" ")[0], r.split(" ").slice(1).join(" ")]));
    expect(regras.get("script-src")).toBe("'self'");
    for (const r of ["default-src", "connect-src", "frame-src", "worker-src", "object-src", "base-uri", "form-action"]) expect(regras.get(r), r).toBe("'none'");
    // Nada de fora do PC: só a própria página e as imagens da aula.
    expect(csp).not.toMatch(/https:|\*|unsafe-eval/);
    expect(regras.get("img-src")).toBe("'self' data: http://recap-aula.localhost recap-aula:");
    const scripts = [...html.matchAll(/<script src="([^"]+)"/g)].map((m) => m[1]);
    expect(scripts.slice(0, 4)).toEqual(["ponte.js", "html.js", "blocos.js", "conversa.js"]);
    expect(scripts.at(-1)).toBe("notes.js");
    expect(html.indexOf("Content-Security-Policy")).toBeLessThan(html.indexOf("<script"));
    expect(html.indexOf('href="notas.css"')).toBeGreaterThan(html.indexOf('href="notes.css"'));
    const tirar = (t: string) => t.replace(/<meta http-equiv[^>]*>\n/, "").replace('<script src="ponte.js"></script>\n<script src="html.js"></script>\n<script src="blocos.js"></script>\n<script src="conversa.js"></script>\n', "").replace('<link rel="stylesheet" href="notas.css">\n', "");
    expect(tirar(html)).toBe(doRepo("Web", "notes.html"));
    expect(ler("public", "web", "ponte.js")).toBe(doRepo("Windows", "src", "notas", "pagina.js"));
  });
});
