import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(windows, "..");
const script = join(windows, "scripts", "partilhados.mjs");
const destino = mkdtempSync(join(tmpdir(), "recap-partilhados-"));
const ler = (...f: string[]) => readFileSync(join(destino, ...f), "utf8");

describe("partilhados.mjs", () => {
  afterAll(() => rmSync(destino, { recursive: true, force: true }));

  it("copia_web_e_prompt", () => {
    execFileSync(process.execPath, [script, destino]);

    const notes = readFileSync(join(destino, "public", "web", "notes.js"));
    expect(notes.equals(readFileSync(join(repo, "Web", "notes.js")))).toBe(true);

    const prompt = readFileSync(join(destino, "nucleo", "gerado", "prompt_sistema_default.md"));
    const original = readFileSync(join(repo, "Apontamentos", "Resources", "prompt_sistema_default.md"));
    expect(prompt.equals(original)).toBe(true);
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
    expect(scripts[0]).toBe("ponte.js");
    expect(scripts.at(-1)).toBe("notes.js");
    expect(html.indexOf("Content-Security-Policy")).toBeLessThan(html.indexOf("<script"));
    expect(html.indexOf('href="notas.css"')).toBeGreaterThan(html.indexOf('href="notes.css"'));
    const tirar = (t: string) => t.replace(/<meta http-equiv[^>]*>\n/, "").replace('<script src="ponte.js"></script>\n', "").replace('<link rel="stylesheet" href="notas.css">\n', "");
    expect(tirar(html)).toBe(readFileSync(join(repo, "Web", "notes.html"), "utf8"));
    expect(ler("public", "web", "ponte.js")).toBe(readFileSync(join(windows, "src", "notas", "pagina.js"), "utf8"));
  });
});
