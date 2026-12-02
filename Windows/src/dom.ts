// Desenhar a partir do estado, sem framework: cada vista devolve uma árvore de `h(...)` e `pintar` muda no ecrã só o que
// ficou diferente. Assim o foco, a seleção e o scroll não se perdem, mesmo com a fila a avisar dez vezes por segundo.
// O texto entra sempre como texto (nunca `innerHTML`) e os estilos pelo CSSOM, para a CSP poder proibir os embutidos.

export type Filho = No | string | number | false | null | undefined | Filho[];
/** Com `memo`, os filhos podem vir numa função: só corre se o memo mudar. */
export type Filhos = Filho | (() => Filho);

export interface Props {
  /** Identifica o elemento entre os irmãos: com a mesma chave, é o mesmo elemento, mude ou não de lugar. */
  chave?: string;
  classe?: string | false | null;
  ao?: { [evento: string]: ((e: any) => void) | undefined };
  estilo?: { [propriedade: string]: string };
  /** O valor de um campo: só se escreve se for outro, para o cursor não saltar. */
  valor?: string;
  /** Corre depois de o elemento entrar na página; o que devolver corre quando ele sair. */
  montar?: (el: any) => void | (() => void);
  /** Corre depois de cada desenho deste elemento. */
  depois?: (el: any) => void;
  /** Enquanto estes valores forem os mesmos, não se volta a desenhar nada aqui dentro. */
  memo?: unknown[];
  [atributo: string]: unknown;
}

export interface No {
  tag: string;
  props: Props;
  filhos: Filhos[];
}

const TEXTO = "#texto";
const PROPRIAS = new Set(["chave", "ao", "estilo", "valor", "montar", "depois", "memo", "classe"]);

export function h(tag: string, props?: Props | null, ...filhos: Filhos[]): No {
  return { tag, props: props ?? {}, filhos };
}

/** O que está desenhado em cada elemento. */
interface Feito {
  no: No;
  el: Node;
  filhos: Feito[];
  limpar?: () => void;
}

const raizes = new WeakMap<Element, Feito[]>();
const feitos = new WeakMap<Node, Feito>();

/** Desenha (ou volta a desenhar) `nos` dentro de `raiz`. */
export function pintar(raiz: Element, nos: Filho): void {
  const depois: (() => void)[] = [];
  raizes.set(raiz, acertar(raiz, raizes.get(raiz) ?? [], planos([nos]), depois, espaco(raiz)));
  depois.forEach((f) => f());
}

function espaco(el: Element): string | null {
  return el.namespaceURI === "http://www.w3.org/2000/svg" ? el.namespaceURI : null;
}

function planos(filhos: Filhos[]): No[] {
  const saida: No[] = [];
  const juntar = (f: Filhos): void => {
    if (typeof f === "function") juntar(f());
    else if (Array.isArray(f)) f.forEach(juntar);
    else if (typeof f === "string" || typeof f === "number") {
      if (f !== "") saida.push({ tag: TEXTO, props: {}, filhos: [String(f)] });
    } else if (f) saida.push(f);
  };
  filhos.forEach(juntar);
  return saida;
}

function acertar(pai: Element, antes: Feito[], nos: No[], depois: (() => void)[], ns: string | null): Feito[] {
  const porChave = new Map<string, Feito>();
  const semChave: Feito[] = [];
  for (const f of antes) {
    if (f.no.props.chave !== undefined) porChave.set(f.no.props.chave, f);
    else semChave.push(f);
  }
  const usados = new Set<Feito>();
  const agora: Feito[] = [];
  let i = 0;
  for (const no of nos) {
    let velho: Feito | undefined;
    if (no.props.chave !== undefined) {
      velho = porChave.get(no.props.chave);
      if (velho && (velho.no.tag !== no.tag || usados.has(velho))) velho = undefined;
    } else {
      // O próximo sem chave do mesmo tipo: um elemento que apareceu ou desapareceu pelo meio não refaz os outros.
      let j = i;
      while (j < semChave.length && semChave[j].no.tag !== no.tag) j++;
      if (j < semChave.length) {
        velho = semChave[j];
        i = j + 1;
      }
    }
    if (velho) usados.add(velho);
    agora.push(velho ? mudar(velho, no, depois) : criar(no, depois, ns));
  }
  for (const f of antes) if (!usados.has(f)) tirar(f);
  let lugar: Node | null = pai.firstChild;
  for (const f of agora) {
    if (f.el === lugar) lugar = lugar.nextSibling;
    else pai.insertBefore(f.el, lugar);
  }
  return agora;
}

function criar(no: No, depois: (() => void)[], ns: string | null): Feito {
  if (no.tag === TEXTO) return { no, el: document.createTextNode(no.filhos[0] as string), filhos: [] };
  const dentro = no.tag === "svg" ? "http://www.w3.org/2000/svg" : ns;
  const el = dentro ? document.createElementNS(dentro, no.tag) : document.createElement(no.tag);
  const feito: Feito = { no, el, filhos: [] };
  feitos.set(el, feito);
  por(el as HTMLElement, {}, no.props);
  feito.filhos = acertar(el, [], planos(no.filhos), depois, dentro);
  if (no.props.valor !== undefined) (el as HTMLInputElement).value = no.props.valor;
  const { montar } = no.props;
  if (montar) depois.push(() => void (feito.limpar = montar(el) || undefined));
  if (no.props.depois) depois.push(() => feito.no.props.depois?.(el));
  return feito;
}

function mudar(f: Feito, no: No, depois: (() => void)[]): Feito {
  const antes = f.no;
  f.no = no;
  if (no.tag === TEXTO) {
    if (antes.filhos[0] !== no.filhos[0]) (f.el as Text).data = no.filhos[0] as string;
    return f;
  }
  const el = f.el as HTMLElement;
  por(el, antes.props, no.props);
  const iguais = no.props.memo && antes.props.memo?.length === no.props.memo.length && no.props.memo.every((v, i) => Object.is(v, antes.props.memo![i]));
  if (!iguais) f.filhos = acertar(el, f.filhos, planos(no.filhos), depois, espaco(el));
  if (no.props.valor !== undefined && (el as HTMLInputElement).value !== no.props.valor) (el as HTMLInputElement).value = no.props.valor;
  if (no.props.depois) depois.push(() => f.no.props.depois?.(el));
  return f;
}

function tirar(f: Feito): void {
  const limpar = (x: Feito): void => {
    x.limpar?.();
    x.filhos.forEach(limpar);
  };
  limpar(f);
  f.el.parentNode?.removeChild(f.el);
}

/** Uma só função por elemento e por evento: procura a da última vez que se desenhou. */
function ouvir(this: Element, e: Event): void {
  feitos.get(this)?.no.props.ao?.[e.type]?.(e);
}

function por(el: HTMLElement, antes: Props, agora: Props): void {
  const classe = agora.classe || "";
  if ((antes.classe || "") !== classe) {
    if (classe) el.setAttribute("class", classe);
    else el.removeAttribute("class");
  }
  for (const nome of new Set([...Object.keys(antes), ...Object.keys(agora)])) {
    if (PROPRIAS.has(nome) || antes[nome] === agora[nome]) continue;
    const v = agora[nome];
    if (v === undefined || v === null || v === false) el.removeAttribute(nome);
    else el.setAttribute(nome, v === true ? "" : String(v));
  }
  for (const nome of Object.keys(antes.ao ?? {})) if (!agora.ao?.[nome]) el.removeEventListener(nome, ouvir);
  for (const nome of Object.keys(agora.ao ?? {})) if (agora.ao![nome] && !antes.ao?.[nome]) el.addEventListener(nome, ouvir);
  const [ea, en] = [antes.estilo ?? {}, agora.estilo ?? {}];
  for (const p of Object.keys(ea)) if (!(p in en)) el.style.removeProperty(p);
  for (const p of Object.keys(en)) if (ea[p] !== en[p]) el.style.setProperty(p, en[p]);
}
