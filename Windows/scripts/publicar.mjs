#!/usr/bin/env node
// Publica uma versão do Recap para Windows, a partir do Mac: pega no instalador que o Actions compilou, assina-o com a chave que só
// está neste Mac e cria a release no repo público. Sem `--publicar` só ensaia: faz tudo menos criar a release.
//
//   node scripts/publicar.mjs --notas notas.txt [--corrida 123] [--publicar]

import { execFileSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import { existsSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { latest, REPO } from "./latest.mjs";

const WINDOWS = join(dirname(fileURLToPath(import.meta.url)), "..");
const REPO_DO_CODIGO = "danielmsrodrigues/recap";
const CHAVE = join(homedir(), ".tauri", "recap-windows.key");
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

/** `f`: o que toca no mundo (o `gh`, o `git`, a assinatura), para se poder testar sem ele. */
export async function publicar({ notas, corrida, publicar: aSerio = false }, f) {
  if (!notas?.trim()) falhar("Faltam as notas da versão: --notas <ficheiro de texto>. É o que a pessoa lê antes de instalar.");

  // O que se publica é o que este commit compilou: nem a versão nem a chave vêm da pasta, que pode ter mudanças por gravar.
  const commit = f.git("rev-parse", "HEAD").trim();
  const conf = JSON.parse(f.git("show", `HEAD:Windows/${CONFIG}`));
  const versao = conf.version;
  const chavePublica = conf.plugins?.updater?.pubkey ?? "";
  if (!chavePublica.trim()) falhar(`A pubkey de ${CONFIG} está vazia: uma versão publicada assim nunca mais se atualizava. Ver "Antes da primeira versão" no README.`);
  if (!f.chaveExiste(CHAVE)) falhar(`Falta a chave privada em ~/.tauri/recap-windows.key.`);

  const campos = "databaseId,event,headSha,status,conclusion,workflowName,url";
  const r = corrida
    ? JSON.parse(f.gh("run", "view", String(corrida), "-R", REPO_DO_CODIGO, "--json", campos))
    : (JSON.parse(f.gh("run", "list", "-R", REPO_DO_CODIGO, "--workflow", "windows.yml", "--commit", commit, "--event", "push", "--limit", "1", "--json", campos))[0] ?? falhar(`Não há nenhuma corrida do workflow Windows, feita por um push, para o commit ${commit.slice(0, 7)}.`));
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
  if (repo.private) falhar(`O repo ${REPO} tem de ser público: a app vai lá sem conta nenhuma.`);
  const etiqueta = `v${versao}`;
  const releases = JSON.parse(f.gh("release", "list", "-R", REPO, "--limit", "1000", "--json", "tagName")).map((x) => x.tagName);
  if (releases.includes(etiqueta)) falhar(`A release ${etiqueta} já existe em ${REPO}. Uma versão publicada não se substitui: sobe o número.`);
  const aFrente = releases.find((x) => /^v\d+\.\d+\.\d+$/.test(x) && maisNova(x, etiqueta));
  if (aFrente) falhar(`Já está publicada a ${aFrente}, mais nova do que a ${etiqueta}: quem a tem não recebia esta.`);

  f.gh("run", "download", String(r.databaseId), "-R", REPO_DO_CODIGO, "-n", "recap-windows-instalador", "-D", f.pasta);
  const nome = `Recap_${versao}_x64-setup.exe`;
  const vieram = readdirSync(f.pasta);
  if (!vieram.includes(nome)) falhar(`O instalador desta corrida devia chamar-se ${nome}, e veio: ${vieram.join(", ") || "nada"}.`);
  if (vieram.length > 1) falhar(`O artefacto devia trazer só o instalador, e veio: ${vieram.join(", ")}.`);
  const instalador = join(f.pasta, nome);
  const dados = readFileSync(instalador);
  if (dados.length > LIMITE) falhar(`O instalador tem ${dados.length} bytes, e o limite são ${LIMITE} (15 MB).`);
  f.dizer(`${nome}: ${dados.length} bytes de ${LIMITE}. SHA-256 ${createHash("sha256").update(dados).digest("hex")}.`);

  f.assinar(CHAVE, instalador, versao);
  const assinatura = readFileSync(`${instalador}.sig`, "utf8");
  conferir(chavePublica, assinatura, dados, versao);
  const json = join(f.pasta, "latest.json");
  writeFileSync(json, latest({ versao, notas, data: f.agora(), ficheiro: nome, assinatura }));
  f.dizer("Assinado, e a assinatura confere com a chave que está na app.");

  if (!aSerio) return f.dizer(`Ensaio: não se publicou nada. Está tudo em ${f.pasta}. Para publicar a ${etiqueta} em ${REPO}, junta --publicar.`);
  const url = f.gh("release", "create", etiqueta, instalador, json, "-R", REPO, "--title", `Recap ${versao}`, "--notes", notas.trim(), "--latest");
  f.dizer(`Publicada: ${url.trim()}`);
}

async function principal() {
  const { values: v } = parseArgs({ options: { notas: { type: "string" }, corrida: { type: "string" }, publicar: { type: "boolean", default: false } } });
  const correr = (programa) => (...a) => execFileSync(programa, a, { cwd: WINDOWS, encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "inherit"] });
  await publicar(
    { notas: v.notas && readFileSync(v.notas, "utf8"), corrida: v.corrida, publicar: v.publicar },
    {
      gh: correr("gh"), git: correr("git"), pasta: mkdtempSync(join(tmpdir(), "recap-publicar-")), chaveExiste: existsSync, dizer: console.log, agora: () => new Date(),
      assinar(chave, ficheiro, versao) {
        // A chave de outra app que esteja no ambiente não pode passar à frente desta. A palavra-passe pede-a o próprio tauri.
        const { TAURI_SIGNING_PRIVATE_KEY: _1, TAURI_SIGNING_PRIVATE_KEY_PATH: _2, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: _3, ...env } = process.env;
        execFileSync("npx", ["tauri", "signer", "sign", "-f", chave, "--app-version", versao, ficheiro], { cwd: WINDOWS, env, stdio: "inherit" });
      },
    },
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  principal().catch((e) => {
    console.error(`\nNão se publicou nada. ${e.message}`);
    process.exit(1);
  });
}
