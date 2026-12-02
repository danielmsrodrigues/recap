import "./estilo.css";
import { escolherApi } from "./api";
import { montar } from "./app";

const raiz = document.getElementById("app")!;
try {
  await montar(raiz, await escolherApi());
} catch (e) {
  const aviso = document.createElement("p");
  aviso.className = "sem-recap";
  aviso.setAttribute("role", "alert");
  aviso.textContent = `O Recap não conseguiu abrir. ${e instanceof Error ? e.message : String(e)}`;
  raiz.replaceChildren(aviso);
}
