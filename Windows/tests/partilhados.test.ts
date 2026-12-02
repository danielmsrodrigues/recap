import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const windows = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(windows, "..");
const script = join(windows, "scripts", "partilhados.mjs");

describe("partilhados.mjs", () => {
  it("copia_web_e_prompt", () => {
    execFileSync(process.execPath, [script]);

    const notes = readFileSync(join(windows, "public", "web", "notes.js"));
    expect(notes.equals(readFileSync(join(repo, "Web", "notes.js")))).toBe(true);

    const prompt = readFileSync(join(windows, "nucleo", "gerado", "prompt_sistema_default.md"));
    const original = readFileSync(join(repo, "Apontamentos", "Resources", "prompt_sistema_default.md"));
    expect(prompt.equals(original)).toBe(true);
  });

  it("remove_ficheiros_antigos_do_destino_e_ignora_a_pasta_de_trabalho", () => {
    const velho = join(windows, "public", "web", "velho.js");
    mkdirSync(dirname(velho), { recursive: true });
    writeFileSync(velho, "x");

    // A partir de outra pasta de trabalho, o resultado tem de ser o mesmo.
    execFileSync(process.execPath, [script], { cwd: repo });

    expect(existsSync(velho)).toBe(false);
    expect(existsSync(join(windows, "public", "web", "notes.js"))).toBe(true);
  });
});
