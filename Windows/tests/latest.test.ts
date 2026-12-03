// O `latest.json` e a publicação, sem GitHub nenhum: o `gh`, o `git` e a assinatura são fingidos, e a chave é descartável.
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { ENDERECO, latest, REPO } from "../scripts/latest.mjs";
import { conferir, LIMITE, publicar } from "../scripts/publicar.mjs";

const raiz = join(fileURLToPath(new URL(".", import.meta.url)), "..");
const ler = (f: string) => readFileSync(join(raiz, f), "utf8");
const dados = (f: string) => join(raiz, "tests/dados/atualizacao", f);
const INSTALADOR = "Recap_9.9.9_x64-setup.exe";
const chave = readFileSync(dados("chave.pub"), "utf8");
const assinatura = readFileSync(dados(`${INSTALADOR}.sig`), "utf8");

describe("latest.json", () => {
  it("tem_a_forma_que_o_updater_do_tauri_le", () => {
    // O mesmo ficheiro é lido pelo updater a sério em `src-tauri/tests/atualizacoes.rs`.
    const feito = latest({ versao: "9.9.9", notas: "\nUma linha.\nOutra linha.\n", data: new Date("2026-12-02T15:00:00.123Z"), ficheiro: INSTALADOR, assinatura: assinatura + "\n" });
    expect(feito).toBe(readFileSync(dados("latest.json"), "utf8").replaceAll("\r\n", "\n"));
    expect(Object.keys(JSON.parse(feito))).toEqual(["version", "notes", "pub_date", "platforms"]);
  });

  it("recusa_o_que_o_updater_nao_aceitava", () => {
    const certo = { versao: "1.0.0", notas: "", data: new Date(0), ficheiro: INSTALADOR, assinatura };
    expect(() => latest({ ...certo, versao: "v1.0" })).toThrow("1.2.3");
    expect(() => latest({ ...certo, assinatura: " " })).toThrow("assinatura");
  });

  it("a_app_procura_onde_se_publica", () => {
    const { updater } = JSON.parse(ler("src-tauri/tauri.conf.json")).plugins;
    expect(updater.endpoints).toEqual([ENDERECO]);
    expect(ENDERECO).toBe("https://github.com/danielmsrodrigues/recap-windows/releases/latest/download/latest.json");
    expect(updater.requireSignedVersion).toBe(true);
  });

  it("a_versao_e_a_mesma_em_todo_o_lado", () => {
    const versao = JSON.parse(ler("src-tauri/tauri.conf.json")).version;
    expect(JSON.parse(ler("package.json")).version).toBe(versao);
    for (const crate of ["nucleo", "src-tauri", "motor"]) expect(/^version = "(.+)"/m.exec(ler(`${crate}/Cargo.toml`))![1], crate).toBe(versao);
    expect(ler("nucleo/src/lib.rs")).toContain(`VERSAO: &str = "${versao}"`);
  });
});

describe("a assinatura", () => {
  const instalador = readFileSync(dados(INSTALADOR));
  it("a_do_tauri_signer_confere_se", () => expect(() => conferir(chave, assinatura, instalador, "9.9.9")).not.toThrow());
  it("outro_ficheiro_outra_versao_ou_outra_chave_nao", () => {
    expect(() => conferir(chave, assinatura, Buffer.concat([instalador, Buffer.from("x")]), "9.9.9")).toThrow("não é deste ficheiro");
    expect(() => conferir(chave, assinatura, instalador, "9.9.8")).toThrow("versão");
    const outra = Buffer.from(Buffer.from(chave, "base64").toString().replace("RWQHTrcj", "RWQHTrck")).toString("base64");
    expect(() => conferir(outra, assinatura, instalador, "9.9.9")).toThrow("outra chave");
  });
});

describe("publicar", () => {
  const HEAD = "a".repeat(40);
  interface Mundo { corrida: object; pubkey: string; versao: string; repo: object | null; releases: string[]; ficheiros: Record<string, Buffer>; chaveExiste: boolean }
  const normal = (): Mundo => ({
    corrida: { databaseId: 7, headSha: HEAD, status: "completed", conclusion: "success", workflowName: "Windows", event: "push", url: "https://x/7" }, pubkey: chave, versao: "9.9.9",
    repo: { private: false }, releases: ["v9.9.8"], ficheiros: { [INSTALADOR]: readFileSync(dados(INSTALADOR)) }, chaveExiste: true,
  });
  async function correr(m: Partial<Mundo> = {}, opcoes: object = {}) {
    const mundo = { ...normal(), ...m };
    const pasta = mkdtempSync(join(tmpdir(), "recap-publicar-"));
    const pedidos: string[][] = [];
    const erros: string[] = [];
    const dito: string[] = [];
    const gh = (...a: string[]) => {
      pedidos.push(a);
      if (a[0] === "run" && a[1] === "list") return JSON.stringify([mundo.corrida]);
      if (a[0] === "run" && a[1] === "view") return JSON.stringify(mundo.corrida);
      if (a[0] === "run" && a[1] === "download") {
        for (const [f, b] of Object.entries(mundo.ficheiros)) writeFileSync(join(pasta, f), b);
        return "";
      }
      if (a[0] === "api") {
        if (!mundo.repo) throw new Error("HTTP 404");
        return JSON.stringify(mundo.repo);
      }
      if (a[0] === "release" && a[1] === "list") return JSON.stringify(mundo.releases.map((tagName) => ({ tagName })));
      if (a[0] === "release" && a[1] === "create") return "https://x/release";
      throw new Error(`gh ${a.join(" ")}`);
    };
    const git = (...a: string[]) => (a[0] === "rev-parse" ? HEAD : JSON.stringify({ version: mundo.versao, plugins: { updater: { pubkey: mundo.pubkey } } }));
    const assinar = (_chave: string, ficheiro: string) => writeFileSync(`${ficheiro}.sig`, assinatura);
    await publicar({ notas: "Uma linha.", ...opcoes }, { gh, git, assinar, pasta, chaveExiste: () => mundo.chaveExiste, dizer: (t: string) => dito.push(t), agora: () => new Date(0) }).catch((e: Error) => erros.push(e.message));
    return { erro: erros[0] ?? null, dito: dito.join("\n"), criou: pedidos.filter((p) => p[0] === "release" && p[1] === "create"), pedidos, pasta };
  }

  it("por_omissao_so_ensaia", async () => {
    const r = await correr();
    expect([r.erro, r.criou]).toEqual([null, []]);
    expect(r.dito).toContain("Ensaio");
    expect(JSON.parse(readFileSync(join(r.pasta, "latest.json"), "utf8")).version).toBe("9.9.9");
    // Nada do que se pediu ao GitHub escreve lá.
    expect(r.pedidos.every((p) => ["list", "view", "download"].includes(p[1]) || (p[0] === "api" && p.length === 2))).toBe(true);
  });

  it("com_publicar_cria_a_release_com_o_instalador_e_o_latest", async () => {
    const r = await correr({}, { publicar: true });
    expect(r.erro).toBeNull();
    expect(r.criou).toHaveLength(1);
    expect(r.criou[0]).toEqual(expect.arrayContaining(["v9.9.9", "-R", REPO, join(r.pasta, INSTALADOR), join(r.pasta, "latest.json")]));
  });

  const corrida = (m: object) => ({ corrida: { ...(normal().corrida as object), ...m } });
  it.each<[string, Partial<Mundo>, string]>([
    ["sem a chave pública na app", { pubkey: " " }, "pubkey"],
    ["sem a chave privada", { chaveExiste: false }, "recap-windows.key"],
    ["com a corrida por acabar", corrida({ status: "in_progress", conclusion: "" }), "não acabou bem"],
    ["com a corrida vermelha", corrida({ conclusion: "failure" }), "não acabou bem"],
    ["com a corrida de outro commit", corrida({ headSha: "b".repeat(40) }), "commit"],
    ["com uma corrida pedida à mão, que pode não trazer o motor da placa gráfica", corrida({ event: "workflow_dispatch" }), "à mão"],
    ["com a corrida de outro workflow", corrida({ workflowName: "Outro" }), "Windows"],
    ["com o instalador de outra versão", { versao: "9.9.10" }, "Recap_9.9.10_x64-setup.exe"],
    ["com dois instaladores", { ficheiros: { [INSTALADOR]: readFileSync(dados(INSTALADOR)), "Recap_1.0.0_x64-setup.exe": Buffer.from("MZ") } }, "só o instalador"],
    ["com mais de 15 MB", { ficheiros: { [INSTALADOR]: Buffer.alloc(LIMITE + 1) } }, "15728640"],
    ["com uma assinatura de outro ficheiro", { ficheiros: { [INSTALADOR]: Buffer.from("MZ outro") } }, "não é deste ficheiro"],
    ["sem o repo", { repo: null }, REPO],
    ["com o repo privado", { repo: { private: true } }, "público"],
    ["com a release já lá", { releases: ["v9.9.9"] }, "já existe"],
    ["com uma release mais nova", { releases: ["v9.10.0", "v9.9.8"] }, "v9.10.0"],
  ])("recusa %s", async (_, mundo, diz) => {
    const r = await correr(mundo, { publicar: true });
    expect(r.erro).toContain(diz);
    expect(r.criou).toEqual([]);
  });

  it("sem_notas_nao_ha_versao", async () => expect((await correr({}, { notas: " " })).erro).toContain("--notas"));
});
