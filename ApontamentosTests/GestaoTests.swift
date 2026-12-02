import Foundation
import Testing
@testable import Apontamentos

@MainActor
struct GestaoTests {
    private func biblioteca() throws -> (Library, URL) {
        let raiz = FileManager.default.temporaryDirectory.appending(path: "gestao-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: raiz, withIntermediateDirectories: true)
        return (Library(raiz: raiz), raiz)
    }

    @Test func editarAulaRenomeiaEMoveDeCadeira() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        let video = raiz.appending(path: "v.mp4")
        try Data().write(to: video)
        let pasta = try lib.criarAula(cadeira: "Cálculo", titulo: "Límites", data: .now, video: video)
        try Disco.escreverApontamentos("# x", em: pasta)
        try lib.criarCadeira(nome: "Álgebra")

        let aula = try #require(lib.aula(em: pasta))
        let nova = try lib.editarAula(aula, titulo: "Autovalores", data: aula.meta.data, cadeira: "Álgebra")
        #expect(nova.deletingLastPathComponent().lastPathComponent == "Álgebra")
        #expect(nova.lastPathComponent.hasSuffix("_Autovalores"))
        #expect(!FileManager.default.fileExists(atPath: pasta.path))
        #expect(Disco.lerApontamentos(nova) == "# x")
        #expect(lib.aula(em: nova)?.meta.titulo == "Autovalores")
        #expect(lib.cadeira(nome: "Cálculo")?.aulas.isEmpty == true)
    }

    @Test func aListaSabeQueAulasTemPDFsEQueCadeirasTemGuia() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        let com = try lib.criarAula(cadeira: "Cálculo", titulo: "Com PDF", data: .now, video: nil)
        let sem = try lib.criarAula(cadeira: "Álgebra", titulo: "Sem PDF", data: .now, video: nil)
        // Os apontamentos exportados também são um PDF, mas não do professor.
        try Data("x".utf8).write(to: sem.appending(path: Disco.apontamentosPDF))
        #expect(lib.aula(em: com)?.temPDFs == false)

        try Data("x".utf8).write(to: com.appending(path: "slides-professor-2.pdf"))
        let cadeira = try #require(lib.cadeira(nome: "Cálculo"))
        try Data("x".utf8).write(to: FichaCadeira.urlPrograma(cadeira.pasta))
        lib.recarregar()
        #expect(lib.aula(em: com)?.temPDFs == true)
        #expect(lib.aula(em: sem)?.temPDFs == false)
        #expect(lib.cadeira(nome: "Cálculo")?.temGuia == true)
        #expect(lib.cadeira(nome: "Álgebra")?.temGuia == false)
    }

    @Test func renomearCadeiraERecusarDuplicado() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        try lib.criarCadeira(nome: "A")
        try lib.criarCadeira(nome: "B")
        let a = try #require(lib.cadeira(nome: "A"))
        #expect(throws: (any Error).self) { try lib.renomearCadeira(a, para: "B") }
        try lib.renomearCadeira(a, para: "Álgebra Lineal")
        #expect(lib.cadeiras.map(\.nome) == ["Álgebra Lineal", "B"])
    }

    @Test func semestreDeduzidoDasDatasOuEscolhido() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        func data(_ texto: String) -> Date { try! Date(texto + "T12:00:00Z", strategy: .iso8601) }
        #expect(Semestre.letivo(data("2026-10-14")) == (2026, 1))
        #expect(Semestre.letivo(data("2027-01-20")) == (2026, 1))
        #expect(Semestre.letivo(data("2027-02-15")) == (2026, 2))

        _ = try lib.criarAula(cadeira: "Empresas", titulo: "A", data: data("2026-10-14"), video: nil)
        _ = try lib.criarAula(cadeira: "Álgebra", titulo: "A", data: data("2027-03-02"), video: nil)
        _ = try lib.criarAula(cadeira: "Redes", titulo: "A", data: data("2027-11-05"), video: nil)
        try lib.criarCadeira(nome: "Vazia")
        let cadeiras = try Library.ler(raiz: raiz, hoje: data("2028-04-01"))
        func semestre(_ nome: String) -> Semestre? { cadeiras.first { $0.nome == nome }?.semestre }
        #expect(semestre("Empresas") == Semestre(ano: 1, numero: 1))
        #expect(semestre("Álgebra") == Semestre(ano: 1, numero: 2))
        #expect(semestre("Redes") == Semestre(ano: 2, numero: 1))
        #expect(semestre("Vazia") == Semestre(ano: 2, numero: 2))

        var meta = try #require(lib.cadeira(nome: "Redes")).meta
        meta.semestre = Semestre(ano: 3, numero: 1)
        try lib.guardarCadeira(meta, cadeira: try #require(lib.cadeira(nome: "Redes")))
        #expect(lib.cadeira(nome: "Redes")?.semestre == Semestre(ano: 3, numero: 1))
        #expect(lib.semestres.first == Semestre(ano: 3, numero: 1))
    }

    @Test func organizacaoSoPorAnoOuSemDivisao() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        func data(_ texto: String) -> Date { try! Date(texto + "T12:00:00Z", strategy: .iso8601) }
        _ = try lib.criarAula(cadeira: "Empresas", titulo: "A", data: data("2026-10-14"), video: nil)
        _ = try lib.criarAula(cadeira: "Álgebra", titulo: "A", data: data("2027-03-02"), video: nil)
        _ = try lib.criarAula(cadeira: "Redes", titulo: "A", data: data("2027-11-05"), video: nil)

        func semestres(_ o: OrganizacaoCurso) throws -> [String: Semestre] {
            Dictionary(uniqueKeysWithValues: try Library.ler(raiz: raiz, organizacao: o).map { ($0.nome, $0.semestre) })
        }
        let porAno = try semestres(.ano)
        #expect(porAno["Empresas"] == Semestre(ano: 1, numero: 0))
        #expect(porAno["Álgebra"] == Semestre(ano: 1, numero: 0))
        #expect(porAno["Redes"] == Semestre(ano: 2, numero: 0))
        #expect(porAno["Empresas"]?.nome == "1.º ano")
        #expect(Set(try semestres(.nenhuma).values) == [.todas])

        // Um ano escolhido em "Só por ano" guarda numero 0; com semestres, o semestre volta a vir das datas.
        var meta = try #require(lib.cadeira(nome: "Álgebra")).meta
        meta.semestre = Semestre(ano: 2, numero: 0)
        try lib.guardarCadeira(meta, cadeira: try #require(lib.cadeira(nome: "Álgebra")))
        #expect(try semestres(.ano)["Álgebra"] == Semestre(ano: 2, numero: 0))
        #expect(try semestres(.anoESemestre)["Álgebra"] == Semestre(ano: 2, numero: 2))

        try lib.alterarPreferencias { $0.organizacaoCurso = .nenhuma }
        #expect(lib.semestres == [.todas])
        #expect(OrganizacaoCurso.nenhuma.opcoes(ate: 1).isEmpty)
        #expect(OrganizacaoCurso.ano.opcoes(ate: 1).count == 1)
        #expect(OrganizacaoCurso.anoESemestre.opcoes(ate: 5).count == 10)
    }

    @Test func calendariosEDuracaoDoCurso() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        func data(_ texto: String) -> Date { try! Date(texto + "T12:00:00Z", strategy: .iso8601) }

        // Brasil: fevereiro a julho é o 1.º semestre, agosto a janeiro o 2.º.
        #expect(Semestre.letivo(data("2027-03-10"), inicios: [2, 8]) == (2027, 1))
        #expect(Semestre.letivo(data("2027-08-10"), inicios: [2, 8]) == (2027, 2))
        #expect(Semestre.letivo(data("2028-01-10"), inicios: [2, 8]) == (2027, 2))
        // Trimestres de setembro, janeiro e abril.
        #expect(Semestre.letivo(data("2026-11-10"), inicios: [9, 1, 4]) == (2026, 1))
        #expect(Semestre.letivo(data("2027-02-10"), inicios: [9, 1, 4]) == (2026, 2))
        #expect(Semestre.letivo(data("2027-06-10"), inicios: [9, 1, 4]) == (2026, 3))
        // Um calendário inválido volta ao de setembro e fevereiro.
        #expect(Semestre.letivo(data("2027-03-10"), inicios: [9, 13]) == (2026, 2))
        #expect(!CalendarioLetivo.valido([9, 4, 1]))
        #expect(!CalendarioLetivo.valido([]))

        _ = try lib.criarAula(cadeira: "Contabilidade", titulo: "A", data: data("2027-03-02"), video: nil)
        _ = try lib.criarAula(cadeira: "Estratégia", titulo: "A", data: data("2027-09-20"), video: nil)
        try lib.alterarPreferencias { $0.inicios = [2, 8] }
        #expect(lib.cadeira(nome: "Contabilidade")?.semestre == Semestre(ano: 1, numero: 1))
        #expect(lib.cadeira(nome: "Estratégia")?.semestre == Semestre(ano: 1, numero: 2))

        try lib.alterarPreferencias { $0.inicios = [9, 1, 4] }
        let estrategia = try #require(lib.cadeira(nome: "Estratégia"))
        #expect(lib.nome(estrategia.semestre) == "2.º ano · 1.º trimestre")
        #expect(lib.rotuloPeriodo == "Trimestre")
        #expect(lib.opcoesSemestre(estrategia).count == 12)
        // Um mestrado de um ano: as escolhas acabam no 2.º ano (o desta cadeira), não no 4.º.
        try lib.alterarPreferencias { $0.duracao = 1 }
        #expect(lib.opcoesSemestre(estrategia).count == 6)

        #expect(CalendarioLetivo.descricao([9, 2]) == "1.º semestre de setembro a janeiro, 2.º de fevereiro a agosto")
        #expect(CalendarioLetivo.descricao([9, 1, 4]) == "1.º trimestre de setembro a dezembro, 2.º de janeiro a março, 3.º de abril a agosto")
        #expect(CalendarioLetivo.descricao([9]) == "o ano letivo começa em setembro")
    }

    @Test func mudarAPastaDasAulas() throws {
        let (lib, raiz) = try biblioteca()
        let outra = FileManager.default.temporaryDirectory.appending(path: "gestao-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: raiz); try? FileManager.default.removeItem(at: outra) }
        let pasta = try lib.criarAula(cadeira: "Cálculo", titulo: "Límites", data: .now, video: nil)
        try Disco.escreverApontamentos("# x", em: pasta)

        try lib.mudarRaiz(para: outra, mover: true)
        #expect(lib.raiz.mesmoCaminho(outra))
        #expect(Disco.lerApontamentos(try #require(lib.cadeira(nome: "Cálculo")?.aulas.first).pasta) == "# x")
        #expect(!FileManager.default.fileExists(atPath: pasta.path))

        // Sem mover, a pasta antiga fica como estava e a lista passa a ser a da pasta nova.
        _ = try lib.criarAula(cadeira: "Álgebra", titulo: "A", data: .now, video: nil)
        try lib.mudarRaiz(para: raiz, mover: false)
        #expect(lib.cadeiras.isEmpty)

        // Nada se move se a pasta nova já tiver uma cadeira com o mesmo nome, nem para dentro da atual.
        try FileManager.default.createDirectory(at: raiz.appending(path: "Cálculo"), withIntermediateDirectories: true)
        #expect(throws: ErroPasta.self) { try Library.moverCadeiras(de: outra, para: raiz) }
        #expect(FileManager.default.fileExists(atPath: outra.appending(path: "Álgebra").path))
        #expect(throws: ErroPasta.self) { try Library.moverCadeiras(de: outra, para: outra.appending(path: "sub")) }
    }

    @Test func revistaEEdicoesManuais() throws {
        let (lib, raiz) = try biblioteca()
        defer { try? FileManager.default.removeItem(at: raiz) }
        let video = raiz.appending(path: "v.mp4")
        try Data().write(to: video)
        let pasta = try lib.criarAula(cadeira: "C", titulo: "T", data: .now, video: video)
        try lib.definirRevista(true, em: pasta)
        #expect(lib.aula(em: pasta)?.meta.revista == true)

        var meta = try Disco.lerMeta(pasta)
        #expect(!meta.temEdicoesManuais)
        meta.geracoes = [Geracao(data: .now.addingTimeInterval(-60), modeloPedido: "m", modeloServido: "m", inputTokens: 0,
                                 outputTokens: 0, cacheReadTokens: 0, cacheWriteTokens: 0, custoUSD: 0, truncada: false)]
        meta.editadoEm = .now
        #expect(meta.temEdicoesManuais)
    }

    @Test func copiaDeSegurancaAntesDeRegenerar() throws {
        let pasta = FileManager.default.temporaryDirectory.appending(path: "copia-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: pasta, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: pasta) }
        try Disco.guardarCopiaApontamentos(em: pasta) // sem apontamentos: não faz nada
        try Disco.escreverApontamentos("v1", em: pasta)
        try Disco.guardarCopiaApontamentos(em: pasta)
        try Disco.escreverApontamentos("v2", em: pasta)
        #expect(try String(contentsOf: pasta.appending(path: Disco.apontamentosAnteriorMD), encoding: .utf8) == "v1")
        #expect(Disco.lerApontamentos(pasta) == "v2")
    }
}
