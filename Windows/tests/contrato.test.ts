// O que atravessa do Rust para a página escreve-se dos dois lados à mão: aqui compara-se, para um nome mudado num só deles
// não se descobrir só na app a correr no Windows.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const raiz = join(fileURLToPath(new URL(".", import.meta.url)), "..");
const ler = (f: string) => readFileSync(join(raiz, f), "utf8");
const camelo = (s: string) => s.replace(/_(\w)/g, (_, l: string) => l.toUpperCase());

const dto = ler("src-tauri/src/dto.rs") + ler("src-tauri/src/dto_ajustes.rs");
const tipos = ler("src/tipos.ts") + ler("src/tipos-ajustes.ts");
const api = ler("src/api.ts") + ler("src/api-ajustes.ts");
const comandos = ler("src-tauri/src/comandos.rs") + ler("src-tauri/src/comandos_ajustes.rs");
const lib = ler("src-tauri/src/lib.rs");

const camposRust = (nome: string) => {
  const corpo = new RegExp(`pub struct ${nome} \\{([\\s\\S]*?)\\n\\}`).exec(dto)![1];
  return [...corpo.matchAll(/^ {4}pub (\w+):/gm)].map((m) => camelo(m[1])).sort();
};
const camposTs = (corpo: string) => [...corpo.matchAll(/(?:^|[{;]|\n)\s*(\w+)\??:/g)].map((m) => m[1]).sort();
const interfaceTs = (nome: string) => new RegExp(`export interface ${nome}(?: extends (\\w+))? \\{([\\s\\S]*?)\\n\\}`).exec(tipos)!;
/** Os campos de primeiro nível (os objetos escritos no próprio sítio não contam). */
const campos = (nome: string): string[] => {
  const [, pai, corpo] = interfaceTs(nome);
  const semDentro = corpo.replace(/\/\*\*[\s\S]*?\*\//g, "").replace(/\{[\s\S]*?\}/g, "x");
  return [...camposTs(semDentro), ...(pai ? campos(pai) : [])].sort();
};

describe("o contrato com o Rust", () => {
  it.each([
    ["ErroUi", "ErroUi"], ["ArranqueDto", "Arranque"], ["CursoDto", "Curso"], ["CadeirasDto", "Cadeiras"], ["SemestreDto", "Semestre"],
    ["CadeiraDto", "Cadeira"], ["AulaPorLerDto", "AulaPorLer"], ["AulaDto", "Aula"], ["AulaAbertaDto", "AulaAberta"],
    ["ApontamentosDto", "Apontamentos"], ["PedidoGuardar", "PedidoGuardar"], ["GuardadosDto", "Guardados"], ["TranscricaoDto", "Transcricao"], ["SegmentoDto", "Segmento"], ["VideosDto", "Videos"], ["VideoOferecidoDto", "VideoOferecido"],
    ["PedidoImportar", "PedidoImportar"], ["PedidoAula", "PedidoAula"], ["ImportadaDto", "Importada"], ["ResultadoDto", "Resultado"],
    ["EstadoFilaDto", "EstadoFila"], ["EstudoDto", "Estudo"], ["PerguntaDto", "Pergunta"], ["CitacaoDto", "Citacao"], ["MaterialDto", "Material"],
    ["PedidoPergunta", "PedidoPergunta"], ["PedidoEstudoDto", "PedidoEstudo"], ["JuntadosDto", "Juntados"], ["JobDto", "Job"], ["EtapaDto", "Etapa"], ["PreparacaoDto", "Preparacao"],
    ["DefinicoesDto", "Definicoes"], ["OpcaoDto", "Opcao"], ["ModeloDto", "Modelo"], ["PedidoDefinicoes", "PedidoDefinicoes"], ["PastaPropostaDto", "PastaProposta"],
    ["PreferenciasDto", "Preferencias"], ["PedidoPreferencias", "PedidoPreferencias"], ["CadeiraEditavelDto", "CadeiraEditavel"], ["PedidoCadeira", "PedidoCadeira"], ["DestinoDto", "Destino"],
  ])("%s e %s têm os mesmos campos", (rust, ts) => {
    expect(camposRust(rust).length).toBeGreaterThan(0);
    expect(campos(ts)).toEqual(camposRust(rust));
  });

  it.each([["VideoDto", "AulaAberta", "video"], ["GerarDto", "AulaAberta", "gerar"], ["PrepararClaudeDto", "Preparacao", "claude"], ["PrepararModeloDto", "Preparacao", "modelo"]])(
    "%s é o objeto %s.%s",
    (rust, ts, campo) => {
      const dentro = new RegExp(`\\b${campo}: \\{([\\s\\S]*?)\\}`).exec(interfaceTs(ts)[2])![1];
      expect(camposTs(dentro)).toEqual(camposRust(rust));
    },
  );

  it("cada_comando_existe_dos_dois_lados_com_os_mesmos_argumentos", () => {
    const registados = [...lib.matchAll(/comandos(?:_\w+)?::(\w+),/g)].map((m) => m[1]).sort();
    const pedidos = [...api.matchAll(/invoke\("(\w+)"(?:, \{ ([^}]*) \})?\)/g)];
    expect(pedidos.map((m) => m[1]).sort()).toEqual(registados);
    for (const [, nome, argumentos] of pedidos) {
      const assinatura = new RegExp(`pub async fn ${nome}\\(([^)]*)\\)`).exec(comandos)![1];
      const doRust = [...assinatura.matchAll(/(\w+): (?!App<|AppHandle|WebviewWindow)/g)].map((m) => camelo(m[1])).sort();
      expect((argumentos ?? "").split(", ").filter(Boolean).sort(), nome).toEqual(doRust);
    }
  });

  it("os_eventos_tem_o_mesmo_nome", () => {
    const doRust = [...new Set([...lib.matchAll(/(?:emit\(|=> )"([\w-]+)"/g)].map((m) => m[1]))].sort();
    const corpo = /export interface Eventos \{([\s\S]*?)\n\}/.exec(api)![1].replace(/\/\*\*[\s\S]*?\*\//g, "");
    const daPagina = [...corpo.matchAll(/^ {2}"?([\w-]+)"?:/gm)].map((m) => m[1]).sort();
    expect(daPagina).toEqual(doRust);
  });

  it("a_pagina_dos_apontamentos_tem_a_mesma_csp_e_o_mesmo_endereco_dos_dois_lados", () => {
    const rust = ler("src-tauri/src/esquema.rs");
    const regras = /const CSP_DAS_NOTAS = \[([\s\S]*?)\n\]/.exec(ler("scripts/partilhados.mjs"))![1];
    expect([...regras.matchAll(/"([^"]+)"/g)].map((m) => m[1]).join("; ")).toBe(/CSP_DAS_NOTAS: &str = "([^"]+)"/.exec(rust)![1]);
    const origem = /ORIGEM_DAS_NOTAS: &str = "([^"]+)"/.exec(rust)![1];
    expect(ler("src/notas/ponte.ts")).toContain(`"${origem}/notas.html"`);
    expect(ler("src/notas/pagina.js")).toContain(`"${new URL(origem).hostname}"`);
    // Nenhuma permissão é para páginas de fora da app.
    expect(ler("src-tauri/capabilities/default.json")).not.toContain("remote");
  });

  it("a_pagina_cabe_numa_csp_fechada", () => {
    const { csp } = JSON.parse(ler("src-tauri/tauri.conf.json")).app.security as { csp: string };
    expect(csp).not.toMatch(/unsafe|https:|\*/);
    // A única página dentro da janela é a dos apontamentos. As imagens das aulas são só para ela.
    expect(/frame-src ([^;]+);/.exec(csp)![1]).toBe("http://recap-notas.pagina.localhost");
    expect(csp).not.toContain("recap-aula");
    const fontes = ["index.html", "src/app.ts", "src/dom.ts", "src/vistas/apontamentos.ts", "src/componentes/menu.ts"].map(ler).join("");
    expect(fontes).not.toMatch(/\son\w+=|innerHTML =|style="/);
  });
});
