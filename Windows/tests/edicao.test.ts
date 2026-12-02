// A edição sozinha, com uma página que responde quando se manda: cada resposta pode chegar depois de já se ter saído.
import { describe, expect, it, vi } from "vitest";
import type { Api } from "../src/api";
import { Edicao } from "../src/notas/edicao";
import type { Notas } from "../src/notas/ponte";
import type { Aula } from "../src/tipos";

function banco() {
  const respostas: ((md: string) => void)[] = [];
  const notas = {
    markdown: vi.fn(() => new Promise<string>((ok) => respostas.push(ok))),
    editar: vi.fn(() => Promise.resolve({ porBlocos: true })), assentar: vi.fn(), largar: vi.fn(), recarregar: vi.fn(),
  };
  const guardar = vi.fn(() => Promise.resolve({ versao: "2", conflito: null, copia: null, aviso: null }));
  const aula = { chave: "a", pasta: "a" } as unknown as Aula;
  const ouvintes = { mudou: vi.fn(), conflito: vi.fn(), copia: vi.fn(), descartada: vi.fn(), agora: () => new Date() };
  const e = new Edicao(aula, { texto: "A\n", versao: "1", editadoEm: null }, { guardarApontamentos: guardar } as unknown as Api, notas as unknown as Notas, ouvintes);
  return { e, notas, guardar, responder: (md: string) => respostas.shift()!(md) };
}

describe("depois de se sair, uma resposta atrasada não faz nada", () => {
  it("a_do_texto_que_se_ia_gravar", async () => {
    const b = banco();
    const aComecar = b.e.comecar();
    b.responder("A\n");
    await aComecar;
    b.e.alterou();
    const aGravar = b.e.gravar();
    b.e.abandonar();
    b.responder("o texto de outra aula\n");
    expect(await aGravar).toBe(false);
    expect(b.guardar).not.toHaveBeenCalled();
    expect(b.notas.assentar).not.toHaveBeenCalled();
  });

  it("a_que_ia_abrir_a_edicao", async () => {
    const b = banco();
    const aComecar = b.e.comecar();
    await b.e.terminar();
    b.responder("A\n");
    expect(await aComecar).toBe(false);
    expect(b.notas.editar).not.toHaveBeenCalledWith(true, "a");
  });

  it("com_a_saida_a_meio_a_pagina_nao_chega_a_abrir_se", async () => {
    const b = banco();
    const aComecar = b.e.comecar();
    let fechou!: (v: { porBlocos: boolean }) => void;
    b.notas.editar.mockImplementationOnce(() => new Promise((ok) => (fechou = ok)));
    const aSair = b.e.terminar();
    b.responder("A\n");
    expect(await aComecar).toBe(false);
    fechou({ porBlocos: true });
    expect(await aSair).toBe(true);
    expect(b.notas.editar.mock.calls).toEqual([[false]]);
  });

  it("um_pedido_largado_ao_sair_nao_e_um_erro", async () => {
    const b = banco();
    b.notas.markdown.mockRejectedValueOnce(new Error("Já se saiu destes apontamentos."));
    const aComecar = b.e.comecar();
    b.e.abandonar();
    expect(await aComecar).toBe(false);
  });

  it("se_se_sai_enquanto_a_pagina_abre_a_edicao_fecha_se_outra_vez", async () => {
    const b = banco();
    const aComecar = b.e.comecar();
    b.responder("A\n");
    let abriu!: (v: { porBlocos: boolean }) => void;
    b.notas.editar.mockImplementationOnce(() => new Promise((ok) => (abriu = ok)));
    await Promise.resolve();
    await Promise.resolve();
    b.e.abandonar();
    abriu({ porBlocos: true });
    expect(await aComecar).toBe(false);
    expect(b.notas.editar.mock.calls.at(-1)).toEqual([false]);
  });
});

describe("os sinais de dentro da página", () => {
  it("nunca_se_mandam_gravar_mesmo_que_ela_os_devolva", async () => {
    const b = banco();
    const aComecar = b.e.comecar();
    b.responder("A\n");
    await aComecar;
    b.e.alterou();
    const aGravar = b.e.gravar();
    b.responder("A \u{10FF24}\n");
    expect(await aGravar).toBe(false);
    expect(b.guardar).not.toHaveBeenCalled();
    expect(b.e.estado.erro).toContain("marcas internas");
    b.e.abandonar();
  });
});
