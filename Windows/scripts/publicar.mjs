#!/usr/bin/env node
// Publica uma versão do Recap para Windows, a partir do Mac: compila o instalador com os motores de uma corrida verde do Actions,
// assina-o com a chave que só está neste Mac e põe-no no repo privado das versões. Compila-se aqui, e não no Actions, porque o
// instalador leva dentro o token que lê esse repo, e o que o Actions faz é público. Sem `--publicar` só ensaia: do GitHub, só lê.
//
//   node scripts/publicar.mjs --notas notas.txt [--corrida 123] [--publicar]

import { execFileSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { doAsset, latest, REPO } from "./latest.mjs";

const WINDOWS = join(dirname(fileURLToPath(import.meta.url)), "..");
const REPO_DO_CODIGO = "danielmsrodrigues/recap";
const CHAVE = join(homedir(), ".tauri", "recap-windows.key");
const FICHEIRO_DO_TOKEN = join(homedir(), ".tauri", "recap-windows-update-token");
const ALVO = "x86_64-pc-windows-msvc";
const CONFIG = "src-tauri/tauri.conf.json";
/** 15 MB. */
export const LIMITE = 15_728_640;

const falhar = (mensagem) => {
  throw new Error(mensagem);
};

/** Confere uma assinatura do `tauri signer` (minisign) como a app a vai conferir: com a chave pública que está dentro dela. */
export function conferir(chavePublica, assinatura, dados, versao) {
  const linhas = (t) => Buffer.from(t.trim(), "base64").toString("utf8").split(/\r?\n/);
  const chave = Buffer.from(linhas(chavePublica)[1] ?? "", "base64");
  const [, primeira = "", comentario = "", global = ""] = linhas(assinatura);
  const a = Buffer.from(primeira, "base64");
  if (chave.length !== 42 || a.length !== 74 || a.subarray(0, 2).toString() !== "ED") falhar("A chave pública ou a assinatura não têm o formato do tauri signer.");
  if (!chave.subarray(2, 10).equals(a.subarray(2, 10))) falhar(`O instalador foi assinado com outra chave, e não com o par da pubkey de ${CONFIG}. Nenhum Recap instalado o aceitava.`);
  const publica = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), chave.subarray(10)]), format: "der", type: "spki" });
  if (!verify(null, createHash("blake2b512").update(dados).digest(), publica, a.subarray(10))) falhar("A assinatura não é deste ficheiro.");
  const confiado = comentario.replace("trusted comment: ", "");
  if (!verify(null, Buffer.concat([a.subarray(10), Buffer.from(confiado)]), publica, Buffer.from(global, "base64"))) falhar("O comentário da assinatura foi mudado.");
  if (!confiado.split("\t").includes(`version:${versao}`)) falhar(`A assinatura não é da versão ${versao}.`);
}

const numeros = (v) => v.replace(/^v/, "").split(".").map(Number);
const maisNova = (a, b) => {
  const [x, y] = [numeros(a), numeros(b)];
  const i = x.findIndex((n, k) => n !== y[k]);
  return i >= 0 && x[i] > y[i];
};

/** O token que vai dentro do instalador. As mensagens nunca o mostram. */
async function tokenParaAApp(f) {
  const token = f.lerToken(FICHEIRO_DO_TOKEN)?.trim();
  if (!token) falhar(`Falta o token em ~/.tauri/recap-windows-update-token: sem ele, o Recap publicado não via versões novas. Ver "Antes da primeira versão" no README.`);
  // Quem tiver o instalador consegue tirá-lo de lá: só pode ser um que se limita a um repo.
  if (!/^github_pat_\w+$/.test(token)) falhar(`O token em ~/.tauri/recap-windows-update-token não é um "fine-grained", dos que se limitam a um repo. Outro não pode ir dentro de um instalador.`);
  const { estado, expira } = await f.experimentar(token);
  if (estado !== 200) falhar(`Com o token de ~/.tauri/recap-windows-update-token não se consegue ler ${REPO} (o GitHub respondeu ${estado}). Pode ter expirado, ou não ter "Contents: Read-only" nesse repo.`);
  f.dizer(`O token lê ${REPO}${expira ? `, até ${expira}` : ""}.`);
  return token;
}

/** Põe no GitHub, e só no fim muda o `latest.json`: é ele que diz aos Recap instalados que há uma versão. */
function porNoGithub(f, { versao, notas, nome, instalador, tamanho, assinatura }) {
  const etiqueta = `v${versao}`;
  const gravar = (ficheiro, texto, mensagem, sha) =>
    f.gh("api", "-X", "PUT", `repos/${REPO}/contents/${ficheiro}`, "-f", `message=${mensagem}`, "-f", `content=${Buffer.from(texto).toString("base64")}`, ...(sha ? ["-f", `sha=${sha}`] : []));
  // Sem nenhum commit não se criam releases.
  if (!JSON.parse(f.gh("api", `repos/${REPO}/branches`)).length) gravar("README.md", "# Recap para Windows: versões\n\nOs instaladores estão nas releases. O `latest.json` é o que a app lê para saber se há uma versão nova.\n", "Primeiro commit");
  try {
    const url = f.gh("release", "create", etiqueta, instalador, "-R", REPO, "--title", `Recap ${versao}`, "--notes", notas.trim(), "--latest");
    const asset = JSON.parse(f.gh("api", `repos/${REPO}/releases/tags/${etiqueta}`)).assets.find((x) => x.name === nome);
    if (asset?.state !== "uploaded" || asset.size !== tamanho) falhar("O instalador não ficou inteiro na release.");
    const atual = JSON.parse(f.gh("api", `repos/${REPO}/contents`)).find((x) => x.name === "latest.json");
    gravar("latest.json", latest({ versao, notas, data: f.agora(), url: asset.url, assinatura }), `Recap ${versao}`, atual?.sha);
    f.dizer(`Publicada: ${url.trim()}`);
  } catch (e) {
    falhar(`${e.message}\nFicou a meio, e nenhum Recap dá por esta versão enquanto o latest.json de ${REPO} não falar nela. Confirma que não fala, apaga o que ficou e tenta outra vez:\n  gh release delete ${etiqueta} -R ${REPO} --cleanup-tag`);
  }
}

/** `f`: o que toca no mundo (o `gh`, o `git`, a compilação, a assinatura, o token), para se poder testar sem ele. */
export async function publicar({ notas, corrida, publicar: aSerio = false }, f) {
  if (!notas?.trim()) falhar("Faltam as notas da versão: --notas <ficheiro de texto>. É o que a pessoa lê antes de instalar.");

  // Compila-se o que está na pasta: tem de ser, sem tirar nem pôr, o commit que o Actions experimentou.
  const mudancas = f.git("status", "--porcelain", "--untracked-files=all").trimEnd();
  if (mudancas) falhar(`Há mudanças por gravar, e só se publica um commit:\n${mudancas}`);
  const commit = f.git("rev-parse", "HEAD").trim();
  const conf = JSON.parse(f.git("show", `HEAD:Windows/${CONFIG}`));
  const versao = conf.version;
  const chavePublica = conf.plugins?.updater?.pubkey ?? "";
  if (!chavePublica.trim()) falhar(`A pubkey de ${CONFIG} está vazia: uma versão publicada assim nunca mais se atualizava. Ver "Antes da primeira versão" no README.`);
  if (!f.chaveExiste(CHAVE)) falhar(`Falta a chave privada em ~/.tauri/recap-windows.key.`);

  const campos = "databaseId,event,headSha,status,conclusion,workflowName,url";
  const r = corrida
    ? JSON.parse(f.gh("run", "view", String(corrida), "-R", REPO_DO_CODIGO, "--json", campos))
    : (JSON.parse(f.gh("run", "list", "-R", REPO_DO_CODIGO, "--workflow", "windows.yml", "--commit", commit, "--event", "push", "--limit", "1", "--json", campos))[0] ?? falhar(`Não há nenhuma corrida do workflow Windows, feita por um push, para o commit ${commit.slice(0, 7)}. Quem a faz correr é a etiqueta: git tag win-v${versao} && git push origin win-v${versao}`));
  if (r.workflowName !== "Windows") falhar(`A corrida ${r.databaseId} é do workflow "${r.workflowName}", e não do Windows.`);
  if (r.event !== "push") falhar(`A corrida ${r.databaseId} foi pedida à mão (${r.event}): o instalador dela pode não trazer o motor da placa gráfica. Só se publica o de um push.`);
  if (r.headSha !== commit) falhar(`A corrida ${r.databaseId} é do commit ${r.headSha.slice(0, 7)} e aqui está o ${commit.slice(0, 7)}. Muda para esse commit, ou espera pela corrida deste.`);
  if (r.status !== "completed" || r.conclusion !== "success") falhar(`A corrida ${r.databaseId} não acabou bem (${r.conclusion || r.status}): ${r.url}`);
  f.dizer(`Corrida ${r.databaseId} verde, do commit ${commit.slice(0, 7)}.`);

  let repo;
  try {
    repo = JSON.parse(f.gh("api", `repos/${REPO}`));
  } catch (e) {
    falhar(`Não se consegue ver o repo ${REPO}: ${e.message}`);
  }
  if (repo.private !== true) falhar(`O repo ${REPO} tem de ser privado.`);
  const etiqueta = `v${versao}`;
  const releases = JSON.parse(f.gh("release", "list", "-R", REPO, "--limit", "1000", "--json", "tagName")).map((x) => x.tagName);
  if (releases.includes(etiqueta)) falhar(`A release ${etiqueta} já existe em ${REPO}. Uma versão publicada não se substitui: sobe o número. (Se ficou a meio, o README diz como se apaga.)`);
  const aFrente = releases.find((x) => /^v\d+\.\d+\.\d+$/.test(x) && maisNova(x, etiqueta));
  if (aFrente) falhar(`Já está publicada a ${aFrente}, mais nova do que a ${etiqueta}: quem a tem não recebia esta.`);

  const token = await tokenParaAApp(f);
  const motor = (variante) => {
    const artefacto = `motor-${variante}`;
    const pasta = join(f.pasta, artefacto);
    f.gh("run", "download", String(r.databaseId), "-R", REPO_DO_CODIGO, "-n", artefacto, "-D", pasta);
    const veio = readdirSync(pasta);
    if (veio.join() !== `recap-motor-${variante}.exe`) falhar(`O artefacto ${artefacto} devia trazer só o recap-motor-${variante}.exe, e trouxe: ${veio.join(", ") || "nada"}.`);
    return join(pasta, veio[0]);
  };
  const { saida, programa } = f.compilar({ cpu: motor("cpu"), vulkan: motor("vulkan") }, token);
  if (!programa.includes(token)) falhar("O programa compilado ficou sem o token: quem o instalasse nunca mais recebia versões novas.");
  const nome = `Recap_${versao}_x64-setup.exe`;
  const vieram = readdirSync(saida);
  if (!vieram.includes(nome)) falhar(`O instalador devia chamar-se ${nome}, e saiu: ${vieram.join(", ") || "nada"}.`);
  if (vieram.length > 1) falhar(`Devia sair só o instalador, e saiu: ${vieram.join(", ")}.`);
  const instalador = join(f.pasta, nome);
  copyFileSync(join(saida, nome), instalador);
  const dados = readFileSync(instalador);
  if (dados.length > LIMITE) falhar(`O instalador tem ${dados.length} bytes, e o limite são ${LIMITE} (15 MB).`);
  f.dizer(`${nome}: ${dados.length} bytes de ${LIMITE}. SHA-256 ${createHash("sha256").update(dados).digest("hex")}.`);

  f.assinar(CHAVE, instalador, versao);
  const assinatura = readFileSync(`${instalador}.sig`, "utf8");
  conferir(chavePublica, assinatura, dados, versao);
  f.dizer("Assinado, e a assinatura confere com a chave que está na app.");

  if (aSerio) return porNoGithub(f, { versao, notas, nome, instalador, tamanho: dados.length, assinatura });
  // O endereço do instalador só se sabe depois de ele lá estar.
  writeFileSync(join(f.pasta, "latest.json"), latest({ versao, notas, data: f.agora(), url: doAsset(0), assinatura }));
  f.dizer(`Ensaio: não se publicou nada. Está tudo em ${f.pasta}. Para publicar a ${etiqueta} em ${REPO}, junta --publicar.`);
}

async function principal() {
  const { values: v } = parseArgs({ options: { notas: { type: "string" }, corrida: { type: "string" }, publicar: { type: "boolean", default: false } } });
  const correr = (programa) => (...a) => execFileSync(programa, a, { cwd: WINDOWS, encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "inherit"] });
  // A chave ou o token de outra app que estejam no ambiente não podem passar à frente dos desta.
  const { TAURI_SIGNING_PRIVATE_KEY: _1, TAURI_SIGNING_PRIVATE_KEY_PATH: _2, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: _3, RECAP_UPDATE_TOKEN: _4, ...env } = process.env;
  const tauri = (args, mais) => execFileSync("npx", ["tauri", ...args], { cwd: WINDOWS, env: { ...env, ...mais }, stdio: "inherit" });
  await publicar(
    { notas: v.notas && readFileSync(v.notas, "utf8"), corrida: v.corrida, publicar: v.publicar },
    {
      gh: correr("gh"), git: correr("git"), pasta: mkdtempSync(join(tmpdir(), "recap-publicar-")), chaveExiste: existsSync, dizer: console.log, agora: () => new Date(),
      lerToken: (ficheiro) => (existsSync(ficheiro) ? readFileSync(ficheiro, "utf8") : null),
      async experimentar(token) {
        const r = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=1`, { headers: { Authorization: `Bearer ${token}`, Accept: "application/vnd.github+json", "User-Agent": "recap-publicar" } });
        return { estado: r.status, expira: r.headers.get("github-authentication-token-expiration") };
      },
      compilar(motores, token) {
        const binarios = join(WINDOWS, "src-tauri", "binaries");
        mkdirSync(binarios, { recursive: true });
        for (const [variante, ficheiro] of Object.entries(motores)) copyFileSync(ficheiro, join(binarios, `recap-motor-${variante}-${ALVO}.exe`));
        const feito = join(WINDOWS, "target", ALVO, "release");
        const saida = join(feito, "bundle", "nsis");
        rmSync(saida, { recursive: true, force: true });
        // O token só vai pelo ambiente. O NSIS precisa do UTF-8 para os nomes com acentos, e a ligação final não cabe na memória com muitas ao mesmo tempo.
        tauri(["build", "--runner", "cargo-xwin", "--target", ALVO, "--bundles", "nsis", "--", "--locked"], { RECAP_UPDATE_TOKEN: token, LC_ALL: "en_US.UTF-8", CARGO_BUILD_JOBS: env.CARGO_BUILD_JOBS ?? "3" });
        return { saida, programa: readFileSync(join(feito, "recap.exe")) };
      },
      // A chave não tem palavra-passe; sem o dizer, o tauri perguntava por ela.
      assinar: (chave, ficheiro, versao) => tauri(["signer", "sign", "-f", chave, "--app-version", versao, ficheiro], { TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" }),
    },
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  principal().catch((e) => {
    console.error(`\nA versão não foi publicada. ${e.message}`);
    process.exit(1);
  });
}
