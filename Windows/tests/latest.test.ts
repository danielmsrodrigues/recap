// O `latest.json` e a publicação, sem GitHub nenhum: o `gh`, o `git` e a assinatura são fingidos, e a chave é descartável.
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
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
    const feito = latest({ versao: "9.9.9", notas: "\nUma linha.\nOutra linha.\n", data: new Date("2026-12-02T15:00:00.123Z"), url: `https://api.github.com/repos/${REPO}/releases/assets/1`, assinatura: assinatura + "\n" });
    expect(feito).toBe(readFileSync(dados("latest.json"), "utf8").replaceAll("\r\n", "\n"));
    expect(Object.keys(JSON.parse(feito))).toEqual(["version", "notes", "pub_date", "platforms"]);
  });

  it("recusa_o_que_o_updater_nao_aceitava", () => {
    const certo = { versao: "1.0.0", notas: "", data: new Date(0), url: `https://api.github.com/repos/${REPO}/releases/assets/1`, assinatura };
    expect(() => latest({ ...certo, versao: "v1.0" })).toThrow("1.2.3");
    expect(() => latest({ ...certo, assinatura: " " })).toThrow("assinatura");
    // Com o endereço da página, um repo privado responde 404.
    expect(() => latest({ ...certo, url: `https://github.com/${REPO}/releases/download/v1.0.0/${INSTALADOR}` })).toThrow("API");
  });

  it("a_app_procura_onde_se_publica", () => {
    const { updater } = JSON.parse(ler("src-tauri/tauri.conf.json")).plugins;
    expect(updater.endpoints).toEqual([ENDERECO]);
    expect(ENDERECO).toBe("https://api.github.com/repos/danielmsrodrigues/recap-windows/contents/latest.json");
    expect(updater.requireSignedVersion).toBe(true);
  });

  it("o_token_nao_entra_no_actions", () => {
    // O repo do código é público, e os artefactos dele também.
    expect(ler("../.github/workflows/windows.yml")).not.toContain("RECAP_UPDATE_TOKEN");
  });

  it("a_etiqueta_que_o_readme_manda_por_faz_correr_o_actions", () => {
    expect(ler("../.github/workflows/windows.yml")).toContain('tags: ["win-v*"]');
    expect(ler("README.md")).toContain("git push origin win-v1.2.3");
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
  const TOKEN = "github_pat_inventado";
  const MOTORES = { "motor-cpu": ["recap-motor-cpu.exe"], "motor-vulkan": ["recap-motor-vulkan.exe"] };
  interface Mundo {
    corrida: object | null; pubkey: string; versao: string; repo: object | null; releases: string[]; chaveExiste: boolean; mudancas: string; token: string | null; leitura: { estado: number; expira: string | null };
    motores: Record<string, string[]>; ficheiros: Record<string, Buffer>; programa: string; ramos: object[]; noRepo: object[]; asset: object; falha: string;
  }
  const normal = (): Mundo => ({
    corrida: { databaseId: 7, headSha: HEAD, status: "completed", conclusion: "success", workflowName: "Windows", event: "push", url: "https://x/7" }, pubkey: chave, versao: "9.9.9",
    repo: { private: true }, releases: ["v9.9.8"], chaveExiste: true, mudancas: "", token: TOKEN + "\n", leitura: { estado: 200, expira: "2027-12-01 10:00:00 UTC" },
    motores: MOTORES, ficheiros: { [INSTALADOR]: readFileSync(dados(INSTALADOR)) }, programa: `MZ...${TOKEN}...`, ramos: [{ name: "main" }], noRepo: [{ name: "README.md", sha: "r" }, { name: "latest.json", sha: "velho" }],
    asset: { name: INSTALADOR, state: "uploaded", size: readFileSync(dados(INSTALADOR)).length, url: ENDERECO_ASSET }, falha: "",
  });
  const ENDERECO_ASSET = `https://api.github.com/repos/${REPO}/releases/assets/1`;
  async function correr(m: Partial<Mundo> = {}, opcoes: object = {}) {
    const mundo = { ...normal(), ...m };
    const pasta = mkdtempSync(join(tmpdir(), "recap-publicar-"));
    const pedidos: string[][] = [];
    const erros: string[] = [];
    const dito: string[] = [];
    const compilacoes: { motores: Record<string, string>; token: string }[] = [];
    const gh = (...a: string[]) => {
      pedidos.push(a);
      if (mundo.falha && a.join(" ").includes(mundo.falha)) throw new Error("HTTP 502");
      if (a[0] === "run" && a[1] === "list") return JSON.stringify(mundo.corrida ? [mundo.corrida] : []);
      if (a[0] === "run" && a[1] === "view") return JSON.stringify(mundo.corrida);
      if (a[0] === "run" && a[1] === "download") {
        const para = a[a.indexOf("-D") + 1];
        mkdirSync(para, { recursive: true });
        for (const f of mundo.motores[a[a.indexOf("-n") + 1]]) writeFileSync(join(para, f), "MZ");
        return "";
      }
      if (a[0] === "api" && a.includes("PUT")) return "{}";
      if (a[0] === "api" && a[1] === `repos/${REPO}/branches`) return JSON.stringify(mundo.ramos);
      if (a[0] === "api" && a[1] === `repos/${REPO}/contents`) return JSON.stringify(mundo.noRepo);
      if (a[0] === "api" && a[1] === `repos/${REPO}/releases/tags/v9.9.9`) return JSON.stringify({ assets: [mundo.asset] });
      if (a[0] === "api" && a[1] === `repos/${REPO}`) {
        if (!mundo.repo) throw new Error("HTTP 404");
        return JSON.stringify(mundo.repo);
      }
      if (a[0] === "release" && a[1] === "list") return JSON.stringify(mundo.releases.map((tagName) => ({ tagName })));
      if (a[0] === "release" && a[1] === "create") return "https://x/release";
      throw new Error(`gh ${a.join(" ")}`);
    };
    const git = (...a: string[]) => (a[0] === "rev-parse" ? HEAD : a[0] === "status" ? mundo.mudancas : JSON.stringify({ version: mundo.versao, plugins: { updater: { pubkey: mundo.pubkey } } }));
    const compilar = (motores: Record<string, string>, token: string) => {
      compilacoes.push({ motores, token });
      const saida = mkdtempSync(join(tmpdir(), "recap-nsis-"));
      for (const [f, b] of Object.entries(mundo.ficheiros)) writeFileSync(join(saida, f), b);
      return { saida, programa: Buffer.from(mundo.programa) };
    };
    const assinar = (_chave: string, ficheiro: string) => writeFileSync(`${ficheiro}.sig`, assinatura);
    const f = { gh, git, compilar, assinar, pasta, chaveExiste: () => mundo.chaveExiste, lerToken: () => mundo.token, experimentar: async () => mundo.leitura, dizer: (t: string) => dito.push(t), agora: () => new Date(0) };
    await publicar({ notas: "Uma linha.", ...opcoes }, f).catch((e: Error) => erros.push(e.message));
    const escreve = (p: string[]) => (p[0] === "release" && p[1] === "create") || p.includes("PUT");
    const escritos = pedidos.filter(escreve);
    // O token nunca vai para um argumento (vê-se na lista de processos) nem para o que se diz.
    expect(JSON.stringify([pedidos, dito, erros])).not.toContain("github_pat_inv");
    return { erro: erros[0] ?? null, dito: dito.join("\n"), escritos, pedidos, pasta, compilacoes };
  }
  const conteudo = (p: string[]) => Buffer.from(p.find((x) => x.startsWith("content="))!.slice(8), "base64").toString();

  it("por_omissao_so_ensaia", async () => {
    const r = await correr();
    expect([r.erro, r.escritos]).toEqual([null, []]);
    expect(r.dito).toContain("Ensaio");
    expect(JSON.parse(readFileSync(join(r.pasta, "latest.json"), "utf8")).version).toBe("9.9.9");
    // Nada do que se pediu ao GitHub escreve lá.
    expect(r.pedidos.every((p) => ["list", "view", "download"].includes(p[1]) || (p[0] === "api" && p.length === 2))).toBe(true);
  });

  it("compila_com_os_motores_da_corrida_e_com_o_token", async () => {
    const { compilacoes: [c], pasta } = await correr();
    expect(c.token).toBe(TOKEN);
    expect(c.motores).toEqual({ cpu: join(pasta, "motor-cpu", "recap-motor-cpu.exe"), vulkan: join(pasta, "motor-vulkan", "recap-motor-vulkan.exe") });
  });

  it("com_publicar_cria_a_release_e_so_no_fim_muda_o_latest", async () => {
    const r = await correr({}, { publicar: true });
    expect(r.erro).toBeNull();
    expect(r.escritos).toHaveLength(2);
    const [release, latestJson] = r.escritos;
    expect(release).toEqual(expect.arrayContaining(["release", "create", "v9.9.9", "-R", REPO, join(r.pasta, INSTALADOR)]));
    expect(latestJson).toEqual(expect.arrayContaining([`repos/${REPO}/contents/latest.json`, "sha=velho"]));
    const escrito = JSON.parse(conteudo(latestJson));
    expect(escrito.platforms["windows-x86_64"]).toEqual({ signature: assinatura.trim(), url: ENDERECO_ASSET });
    expect(r.pedidos.at(-1)).toBe(latestJson);
  });

  it("num_repo_vazio_comeca_pelo_readme", async () => {
    const r = await correr({ ramos: [], noRepo: [], releases: [] }, { publicar: true });
    expect(r.erro).toBeNull();
    expect(r.escritos.map((p) => p.find((x) => x.startsWith("repos/")) ?? "release")).toEqual([`repos/${REPO}/contents/README.md`, "release", `repos/${REPO}/contents/latest.json`]);
    expect(r.escritos[2].some((x) => x.startsWith("sha="))).toBe(false);
  });

  it.each<[string, Partial<Mundo>]>([
    ["o instalador não ficou lá inteiro", { asset: { name: INSTALADOR, state: "uploaded", size: 3, url: ENDERECO_ASSET } }],
    ["o instalador não aparece", { asset: { name: "outro.exe", state: "uploaded", size: 3, url: ENDERECO_ASSET } }],
    ["não se consegue mudar o latest", { falha: "contents/latest.json" }],
    ["a release falha a meio", { falha: "release create" }],
  ])("se_%s_diz_como_se_arruma", async (_, mundo) => {
    const r = await correr(mundo, { publicar: true });
    expect(r.erro).toContain("gh release delete v9.9.9");
    expect(r.erro).toContain("nenhum Recap");
    if (!mundo.falha) expect(r.escritos.filter((p) => p.includes("PUT"))).toEqual([]);
  });

  const corrida = (m: object) => ({ corrida: { ...(normal().corrida as object), ...m } });
  it.each<[string, Partial<Mundo>, string]>([
    ["sem a chave pública na app", { pubkey: " " }, "pubkey"],
    ["sem a chave privada", { chaveExiste: false }, "recap-windows.key"],
    ["sem o token", { token: null }, "recap-windows-update-token"],
    ["com um token que dá mais do que ler um repo", { token: "ghp_inventado" }, "fine-grained"],
    ["com um token que o GitHub recusa", { leitura: { estado: 401, expira: null } }, "401"],
    ["com mudanças por gravar", { mudancas: " M Windows/src/api.ts\n" }, "src/api.ts"],
    ["sem nenhuma corrida de um push", { corrida: null }, "git push origin win-v9.9.9"],
    ["com a corrida por acabar", corrida({ status: "in_progress", conclusion: "" }), "não acabou bem"],
    ["com a corrida vermelha", corrida({ conclusion: "failure" }), "não acabou bem"],
    ["com a corrida de outro commit", corrida({ headSha: "b".repeat(40) }), "commit"],
    ["com uma corrida pedida à mão, que pode não trazer o motor da placa gráfica", corrida({ event: "workflow_dispatch" }), "à mão"],
    ["com a corrida de outro workflow", corrida({ workflowName: "Outro" }), "Windows"],
    ["com um artefacto que não traz só o motor", { motores: { ...MOTORES, "motor-vulkan": ["recap-motor-vulkan.exe", "outro.dll"] } }, "motor-vulkan"],
    ["com o instalador de outra versão", { versao: "9.9.10" }, "Recap_9.9.10_x64-setup.exe"],
    ["com dois instaladores", { ficheiros: { [INSTALADOR]: readFileSync(dados(INSTALADOR)), "Recap_1.0.0_x64-setup.exe": Buffer.from("MZ") } }, "só o instalador"],
    ["com um programa que ficou sem o token", { programa: "MZ" }, "sem o token"],
    ["com mais de 15 MB", { ficheiros: { [INSTALADOR]: Buffer.alloc(LIMITE + 1) } }, "15728640"],
    ["com uma assinatura de outro ficheiro", { ficheiros: { [INSTALADOR]: Buffer.from("MZ outro") } }, "não é deste ficheiro"],
    ["sem o repo", { repo: null }, REPO],
    ["com o repo público", { repo: { private: false } }, "privado"],
    ["com a release já lá", { releases: ["v9.9.9"] }, "já existe"],
    ["com uma release mais nova", { releases: ["v9.10.0", "v9.9.8"] }, "v9.10.0"],
  ])("recusa %s", async (_, mundo, diz) => {
    const r = await correr(mundo, { publicar: true });
    expect(r.erro).toContain(diz);
    expect(r.escritos).toEqual([]);
  });

  it("sem_notas_nao_ha_versao", async () => expect((await correr({}, { notas: " " })).erro).toContain("--notas"));
});
