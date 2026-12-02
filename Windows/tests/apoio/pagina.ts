// A página dos apontamentos a sério (a `notas.html` gerada, com o `notes.js` do Mac sem alterações) numa janela do jsdom, e
// uma iframe a fingir que a liga à da app. O jsdom não diz a origem nem a janela de quem manda uma mensagem: diz-se aqui.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { JSDOM } from "jsdom";
import { vi } from "vitest";

const web = join(import.meta.dirname, "..", "..", "public", "web");
const ler = (f: string) => readFileSync(join(web, f), "utf8");

export const ORIGEM_NOTAS = "http://recap-notas.pagina.localhost";
export const ORIGEM_APP = "http://tauri.localhost";

export interface Pagina {
  janela: any;
  documento: Document;
  /** O que a página mandou à app. */
  mandadas: any[];
  /** Uma mensagem à página, vinda de onde se disser. */
  receber(dados: unknown, de?: { origem?: string; janela?: unknown }): void;
  fechar(): void;
}

/** Com `app`, as mensagens chegam mesmo à janela dela. */
export function abrirPagina(x: { endereco?: string; app?: { janela: any; origem: string }; antes?: (janela: any) => void } = {}): Pagina {
  const endereco = x.endereco ?? `${ORIGEM_NOTAS}/notas.html`;
  const origemDaApp = x.app?.origem ?? ORIGEM_APP;
  const mandadas: any[] = [];
  const html = ler("notas.html");
  const scripts = [...html.matchAll(/<script src="([^"]+)"><\/script>/g)].map((m) => m[1]);
  const dom = new JSDOM(html, { url: endereco, runScripts: "outside-only", pretendToBeVisual: true });
  const j = dom.window as any;
  const origem = new URL(endereco).origin;
  const pai = {
    postMessage(dados: unknown, destino: string) {
      if (destino !== origemDaApp) throw new Error(`mandou para ${destino}`);
      const copia = structuredClone(dados);
      mandadas.push(copia);
      x.app?.janela.dispatchEvent(new x.app.janela.MessageEvent("message", { data: copia, origin: origem, source: j }));
    },
  };
  Object.defineProperty(j, "parent", { value: pai });
  // O que o jsdom não tem e o notes.js usa.
  j.matchMedia = () => ({ matches: false, addEventListener() {} });
  j.document.execCommand = vi.fn(() => true);
  j.document.queryCommandState = () => false;
  j.scrollTo = vi.fn();
  j.scrollBy = vi.fn();
  j.Element.prototype.scrollIntoView = vi.fn();
  j.Range.prototype.getBoundingClientRect = () => ({ top: 100, bottom: 120, left: 0, right: 10 });
  j.Range.prototype.getClientRects = () => [{ top: 100, bottom: 120, left: 0, right: 10 }];
  x.antes?.(j);
  for (const s of scripts) j.eval(ler(s));
  j.document.dispatchEvent(new j.Event("DOMContentLoaded", { bubbles: true }));
  return {
    janela: j,
    documento: j.document,
    mandadas,
    receber: (dados, de = {}) =>
      void j.dispatchEvent(new j.MessageEvent("message", { data: dados, origin: de.origem ?? origemDaApp, source: "janela" in de ? de.janela : pai })),
    fechar: () => j.close(),
  };
}

/** Uma iframe da app com a página lá dentro. Devolve-a já carregada. */
export function encherIframe(iframe: HTMLIFrameElement, janelaDaApp: any = window): Pagina {
  const origem = janelaDaApp.location.origin;
  // Como no `npm run dev`: a página vem da mesma origem da app.
  const p = abrirPagina({ endereco: new URL(iframe.getAttribute("src")!, origem).href, app: { janela: janelaDaApp, origem } });
  const alvo = {
    postMessage(dados: unknown, destino: string) {
      if (destino !== origem) throw new Error(`mandou para ${destino}`);
      p.receber(structuredClone(dados));
    },
  };
  // A app confirma que a mensagem vem da janela da iframe: tem de ser a mesma.
  Object.defineProperty(iframe, "contentWindow", { configurable: true, get: () => Object.assign(p.janela, alvo) });
  iframe.dispatchEvent(new Event("load"));
  return p;
}
