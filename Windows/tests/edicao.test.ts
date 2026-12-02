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
    editar: vi.fn(() => Promise.resolve()), assentar: vi.fn(), largar: vi.fn(), recarregar: vi.fn(),
  };
  const guardar = vi.fn(() => Promise.resolve({ versao: "2", conflito: null, aviso: null }));
  const aula = { chave: "a", pasta: "a" } as unknown as Aula;
  const ouvintes = { mudou: vi.fn(), conflito: vi.fn(), descartada: vi.fn(), agora: () => new Date() };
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
});
