import "./estilo.css";
import { escolherApi } from "./api";
import { montar } from "./app";
import type { Simulado } from "./simulado";

const raiz = document.getElementById("app")!;
try {
  const api = await escolherApi();
  const { loja } = await montar(raiz, api);
  if (import.meta.env.DEV && "demonstrar" in api) await (api as Simulado).demonstrar(loja);
} catch (e) {
  const aviso = document.createElement("p");
  aviso.className = "sem-recap";
  aviso.setAttribute("role", "alert");
  aviso.textContent = `O Recap não conseguiu abrir. ${e instanceof Error ? e.message : String(e)}`;
  raiz.replaceChildren(aviso);
}
