//! Um PDF a sério: uma aula inventada, a página dos apontamentos numa janela escondida e o WebView2 a imprimi-la. Só corre no Windows
//! (no Actions: `windows.yml`), e sem o arnês de testes: a janela pede a thread principal.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows_a_serio::correr()
}

#[cfg(windows)]
mod windows_a_serio {
    use nucleo::disco::{gravar, Documento};
    use nucleo::AulaMeta;
    use recap_lib::aplicacao::{Aplicacao, Pecas};
    use recap_lib::definicoes::DefinicoesGuardadas;
    use recap_lib::descargas::Descargas;
    use recap_lib::servicos::{SemCredenciais, ServicosDaApp};
    use recap_lib::sistema::{Sistema, SistemaReal};
    use recap_lib::{esquema, exportar, plataforma, vigia};
    use std::borrow::Cow;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Instant;
    use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
    use tauri::{AppHandle, Assets, Manager, RunEvent, Wry};

    /// A página dos apontamentos, dos ficheiros que o `npm test` (ou o `npm run build`) gera.
    struct DaPasta;

    impl Assets<Wry> for DaPasta {
        fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
            let publica = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public");
            fs::read(publica.join(key.as_ref().trim_start_matches('/'))).ok().map(Cow::Owned)
        }
        fn iter(&self) -> Box<AssetsIter<'_>> {
            Box::new(std::iter::empty())
        }
        fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
            Box::new(std::iter::empty())
        }
    }

    pub fn correr() {
        let pasta = std::env::temp_dir().join(format!("recap exportar João {}", std::process::id()));
        let aula = pasta.join("Aulas/Cálculo/2026-10-01_Derivadas");
        inventar(&aula);
        let mut contexto = tauri::test::mock_context(DaPasta);
        contexto.config_mut().identifier = "pt.danielrodrigues.recap.teste".into();
        let app = aplicacao(&pasta);
        esquema::registar(tauri::Builder::default())
            .setup(move |t| {
                t.manage(app.clone());
                let tauri = t.handle().clone();
                std::thread::spawn(move || {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| testar(&app, &tauri, &pasta, &aula)));
                    let _ = fs::remove_dir_all(&pasta);
                    // Um pânico noutra thread não acabava com a janela.
                    std::process::exit(i32::from(r.is_err()));
                });
                Ok(())
            })
            .build(contexto)
            .expect("o Tauri não arrancou")
            .run(|_, e| {
                // Ao fechar a janela escondida não sobra nenhuma.
                if let RunEvent::ExitRequested { api, .. } = e {
                    api.prevent_exit();
                }
            });
    }

    fn inventar(aula: &Path) {
        fs::create_dir_all(aula.join("slides-pdf")).unwrap();
        let data = chrono::Utc::now();
        gravar(&aula.join("aula.json"), &Documento::novo(AulaMeta::nova("Aula 4 · Derivadas", data, None))).unwrap();
        fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/dados/aula/slides-pdf/pagina-07.png"), aula.join("slides-pdf/pagina-07.png")).unwrap();
        let mut md = String::from(
            "# Derivadas\n\nA derivada é $f'(x) = \\lim_{h \\to 0} \\frac{f(x+h) - f(x)}{h}$.\n\n$$\\int_0^1 x^2\\,dx = \\frac{1}{3}$$\n\n\
             > ⚠️ Erro comum: esquecer o limite.\n\n![Slide 7](slides-pdf/pagina-07.png)\n\n```mermaid\nflowchart TD\n  A[Função] --> B[Derivada]\n```\n\n\
             | função | derivada |\n|---|---|\n| $x^2$ | $2x$ |\n\n",
        );
        for n in 1..=60 {
            md += &format!("## Secção {n}\n\nUm parágrafo com acentos (ação, porquê) para encher a folha, e outra frase a seguir.\n\n");
        }
        fs::write(aula.join("apontamentos.md"), md).unwrap();
    }

    fn aplicacao(pasta: &Path) -> Arc<Aplicacao> {
        let definicoes = Arc::new(DefinicoesGuardadas::nova(pasta.join("Recap/definicoes.json"), pasta.join("Aulas")));
        let descargas = Arc::new(Descargas::nova(pasta.join("modelos")));
        let sistema: Arc<dyn Sistema> = Arc::new(SistemaReal);
        let credenciais = Arc::new(SemCredenciais);
        let servicos = Arc::new(ServicosDaApp::novos(definicoes.clone(), descargas.clone(), sistema.clone(), credenciais.clone(), pasta.join("bin")));
        Aplicacao::nova(Pecas {
            definicoes,
            sistema,
            credenciais,
            servicos,
            descargas,
            fila_json: pasta.join("fila.json"),
            vigiar: vigia::vigiar_a_serio(),
            avisar: Box::new(|_| {}),
        })
    }

    fn testar(app: &Arc<Aplicacao>, tauri: &AppHandle, pasta: &Path, aula: &Path) {
        let fora = pasta.join("Fora");
        fs::create_dir_all(&fora).unwrap();
        // Duas vezes: a segunda janela abre depois de a primeira se fechar.
        for nome in ["Aula 4 (ação).pdf", "outra.pdf"] {
            let inicio = Instant::now();
            let destino = app.escolhido(&aula.to_string_lossy(), true, fora.join(nome)).unwrap();
            app.exportar_pdf(&destino.id, &|md, base| exportar::imprimir(tauri, md, base)).unwrap_or_else(|e| panic!("{}", e.mensagem));
            let f = fora.join(nome);
            let pdf = fs::read(&f).unwrap();
            // Para se poder ver à mão, e o Actions o guardar.
            fs::write(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("apontamentos-de-teste.pdf"), &pdf).unwrap();
            let paginas = plataforma::paginas_pdf().paginas(&f).unwrap();
            println!("{nome}: {} bytes, {paginas} páginas, {:?}", pdf.len(), inicio.elapsed());
            assert!(pdf.starts_with(b"%PDF"));
            assert!(paginas >= 3, "60 secções não cabem em {paginas} páginas");
            let tem = |t: &[u8]| pdf.windows(t.len()).any(|w| w == t);
            assert!(tem(b"/Subtype /Image"), "o slide não está no PDF");
            assert!(tem(b"KaTeX"), "as letras das fórmulas não estão no PDF");
            assert_eq!(fs::read(aula.join("apontamentos.pdf")).unwrap(), pdf);
            assert_eq!(fs::read_dir(&fora).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count(), 0);
        }
    }
}
