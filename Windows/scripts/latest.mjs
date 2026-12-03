// O `latest.json` que o Recap lê para saber se há uma versão nova (o formato é o do updater do Tauri).

/** O repo privado das versões do Windows. Não pode ser o `recap`: as apps do Mac leem lá a última release. */
export const REPO = "danielmsrodrigues/recap-windows";
const API = `https://api.github.com/repos/${REPO}`;
export const ENDERECO = `${API}/contents/latest.json`;
/** O endereço de um ficheiro de uma release na API: o da página não serve, porque num repo privado não aceita o token. */
export const doAsset = (id) => `${API}/releases/assets/${id}`;

/** `assinatura`: o que está no `.sig`. `url`: o do instalador na API do GitHub. */
export function latest({ versao, notas, data, url, assinatura }) {
  if (!/^\d+\.\d+\.\d+$/.test(versao)) throw new Error(`A versão tem de ser como 1.2.3, e é "${versao}".`);
  if (!assinatura.trim()) throw new Error("Falta a assinatura do instalador.");
  if (!url.startsWith(doAsset(""))) throw new Error(`O instalador tem de se pedir à API do GitHub, e o endereço é "${url}".`);
  const dados = {
    version: versao,
    notes: notas.trim(),
    pub_date: data.toISOString().replace(/\.\d+Z$/, "Z"),
    platforms: { "windows-x86_64": { signature: assinatura.trim(), url } },
  };
  return JSON.stringify(dados, null, 2) + "\n";
}
