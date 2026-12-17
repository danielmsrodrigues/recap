import CoreTransferable
import Foundation
import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

/// Tirar da aula uma cópia de um ficheiro juntado (PDF do professor, outro material), com o nome original:
/// na pasta da aula os PDFs chamam-se `slides-professor.pdf`, `slides-professor-2.pdf`…
enum Descarregar {
    /// O nome com que a cópia sai: o dado, com a extensão do ficheiro se lhe faltar.
    static func nome(_ nome: String, de url: URL) -> String {
        let ext = url.pathExtension
        let limpo = nome.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
        guard !ext.isEmpty, (limpo as NSString).pathExtension.lowercased() != ext.lowercased() else { return limpo }
        return limpo + "." + ext
    }

    #if os(macOS)
    /// "Guardar como" na pasta Descargas, e copia para onde se escolher (substitui se já lá houver um igual).
    @MainActor
    static func guardar(_ url: URL, como nome: String) {
        let painel = NSSavePanel()
        painel.nameFieldStringValue = Self.nome(nome, de: url)
        painel.directoryURL = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
        painel.canCreateDirectories = true
        guard painel.runModal() == .OK, let destino = painel.url else { return }
        do {
            if FileManager.default.fileExists(atPath: destino.path) { try FileManager.default.removeItem(at: destino) }
            try FileManager.default.copyItem(at: url, to: destino)
            NSWorkspace.shared.activateFileViewerSelecting([destino])
        } catch {
            let alerta = NSAlert(error: error)
            alerta.messageText = "Não foi possível guardar \"\(painel.nameFieldStringValue)\"."
            alerta.runModal()
        }
    }
    #endif
}

/// Para o `ShareLink` do iPhone ("Guardar em Ficheiros"…): sai com o nome original, não o da pasta da aula.
struct FicheiroParaDescarregar: Transferable {
    let url: URL
    let nome: String

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .data) { f in
            let pasta = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
            try FileManager.default.createDirectory(at: pasta, withIntermediateDirectories: true)
            let copia = pasta.appending(path: Descarregar.nome(f.nome, de: f.url))
            try FileManager.default.copyItem(at: f.url, to: copia)
            return SentTransferredFile(copia)
        }
    }
}

/// O botão de descarregar: "Guardar como" no Mac, a folha de partilha no iPhone.
struct BotaoDescarregar: View {
    let url: URL
    let nome: String
    var titulo = "Descarregar"

    var body: some View {
        #if os(macOS)
        Button { Descarregar.guardar(url, como: nome) } label: { Label(titulo, systemImage: "arrow.down.circle") }
        #else
        ShareLink(item: FicheiroParaDescarregar(url: url, nome: nome), preview: SharePreview(Descarregar.nome(nome, de: url))) {
            Label(titulo, systemImage: "arrow.down.circle")
        }
        #endif
    }
}
