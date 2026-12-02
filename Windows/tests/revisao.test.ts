import { describe, expect, it } from "vitest";
import { estadoDaCadeira, matizes, porDia, porRever, proximaPorRever, semana, semestres, sigla } from "../src/revisao";
import { dataComAno, dataCurta, duracao, megas, nomeDoDia, tempo } from "../src/datas";
import type { Aula, Cadeira, Caminho, Chave } from "../src/tipos";

const chave = (t: string) => t as Chave;
const aula = (pasta: string, data: string, extra: Partial<Aula> = {}): Aula => ({
  pasta: pasta as Caminho, chave: chave(pasta), cadeira: "Álgebra", titulo: pasta, tema: pasta, numero: 1, data, criadaEm: data, duracao: null,
  revista: false, temTranscricao: true, temApontamentos: true, temPdfs: false, ...extra,
});
const cadeira = (nome: string, aulas: Aula[], extra: Partial<Cadeira> = {}): Cadeira => ({
  nome, pasta: nome as Caminho, chave: chave(nome), idioma: "es", cor: null, semestre: { ano: 1, numero: 1, nome: "1.º ano · 1.º semestre" }, temGuia: false,
  porLer: null, aulas, aulasPorLer: [], proximoTitulo: "Aula 1", ...extra,
});

describe("revisao, igual ao Mac", () => {
  it("siglas", () => {
    expect(["Álgebra Lineal", "Fundamentos de Empresas e Economia", "Probabilidade e Estatística", "Cálculo", ""].map(sigla)).toEqual([
      "ÁL", "FE", "PE", "CÁ", "?",
    ]);
  });

  it("cores_saem_do_nome_e_nao_se_repetem_ate_oito", () => {
    // Os mesmos matizes que o Mac dá (o hash do nome em NFD, módulo 8).
    expect(matizes([{ nome: "Cálculo", cor: null }]).get("Cálculo")).toBe(140);
    expect(matizes([{ nome: "Álgebra Lineal", cor: null }]).get("Álgebra Lineal")).toBe(140);
    const nfd = "Cálculo".normalize("NFD");
    expect(matizes([{ nome: nfd, cor: null }]).get(nfd)).toBe(140);
    const oito = Array.from({ length: 8 }, (_, i) => ({ nome: `Cadeira ${i}`, cor: null }));
    expect(new Set(matizes(oito).values()).size).toBe(8);
    expect(matizes([...oito].reverse())).toEqual(matizes(oito));
    // Uma cor escolhida à mão fica, e a automática não a usa.
    const m = matizes([{ nome: "Cálculo", cor: null }, { nome: "X", cor: 1 }]);
    expect(m.get("X")).toBe(140);
    expect(m.get("Cálculo")).not.toBe(140);
  });

  it("por_rever_so_com_apontamentos_e_a_mais_recente_primeiro", () => {
    const c = cadeira("Álgebra", [
      aula("a", "2026-10-01T10:00:00Z"),
      aula("b", "2026-10-08T10:00:00Z"),
      aula("c", "2026-10-09T10:00:00Z", { temApontamentos: false }),
      aula("d", "2026-10-10T10:00:00Z", { revista: true }),
    ]);
    expect(porRever([c]).map((a) => a.pasta)).toEqual(["b", "a"]);
    expect(proximaPorRever(chave("b"), [c])?.pasta).toBe("a");
    expect(estadoDaCadeira(c)).toBe(2);
    expect(estadoDaCadeira(cadeira("x", [aula("d", "2026-10-10T10:00:00Z", { revista: true })]))).toBe("emDia");
    expect(estadoDaCadeira(cadeira("x", []))).toBe("semNada");
  });

  it("esta_semana_sao_os_ultimos_sete_dias", () => {
    const agora = new Date(2026, 11, 2, 15);
    const c = cadeira("x", [aula("a", new Date(2026, 10, 24, 10).toISOString()), aula("b", new Date(2026, 10, 26, 10).toISOString())]);
    expect(semana([c], agora).map((a) => a.pasta)).toEqual(["b"]);
  });

  it("semestres_do_mais_recente_para_o_mais_antigo", () => {
    const s = (ano: number, numero: number) => ({ ano, numero, nome: `${ano}/${numero}` });
    const lista = [s(1, 1), s(2, 1), s(1, 2), s(2, 1)].map((semestre, i) => cadeira(String(i), [], { semestre }));
    expect(semestres(lista).map((x) => x.nome)).toEqual(["2/1", "1/2", "1/1"]);
  });

  it("dias_com_nome", () => {
    const agora = new Date(2026, 11, 2, 15);
    const aulas = [aula("a", new Date(2026, 11, 2, 9).toISOString()), aula("b", new Date(2026, 11, 2, 8).toISOString()), aula("c", new Date(2026, 11, 1, 8).toISOString())];
    expect(porDia(aulas, agora).map((g) => [g.nome, g.aulas.length])).toEqual([["Hoje", 2], ["Ontem", 1]]);
    expect(nomeDoDia(new Date(2026, 9, 21), agora)).toBe("Quarta-feira, 21 de outubro");
  });

  it("datas_e_tamanhos", () => {
    const d = new Date(2026, 9, 3, 12).toISOString();
    expect([dataCurta(d), dataComAno(d)]).toEqual(["3 out", "3\u00a0out\u00a02026"]);
    expect([tempo(0), tempo(65.9), tempo(5399)]).toEqual(["00:00", "01:05", "89:59"]);
    expect([duracao(40), duracao(2700), duracao(5520)]).toEqual(["40 s", "45 min", "1 h 32 min"]);
    expect(megas(574_041_195)).toBe("574 MB");
  });
});
