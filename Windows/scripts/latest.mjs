// O `latest.json` que o Recap lê para saber se há uma versão nova (o formato é o do updater do Tauri).

/** O repo público das versões do Windows. Não pode ser o `recap`: as apps do Mac leem lá a última release. */
export const REPO = "danielmsrodrigues/recap-windows";
export const ENDERECO = `https://github.com/${REPO}/releases/latest/download/latest.json`;

/** `assinatura`: o que está no `.sig`. `ficheiro`: o nome do instalador na release. */
export function latest({ versao, notas, data, ficheiro, assinatura }) {
  if (!/^\d+\.\d+\.\d+$/.test(versao)) throw new Error(`A versão tem de ser como 1.2.3, e é "${versao}".`);
  if (!assinatura.trim()) throw new Error("Falta a assinatura do instalador.");
  const dados = {
    version: versao,
    notes: notas.trim(),
    pub_date: data.toISOString().replace(/\.\d+Z$/, "Z"),
    platforms: { "windows-x86_64": { signature: assinatura.trim(), url: `https://github.com/${REPO}/releases/download/v${versao}/${encodeURIComponent(ficheiro)}` } },
  };
  return JSON.stringify(dados, null, 2) + "\n";
}
