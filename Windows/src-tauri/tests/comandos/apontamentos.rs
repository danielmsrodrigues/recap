//! Ler e gravar os apontamentos editados.

use super::*;
use nucleo::geracao::trinco_dos_apontamentos;
use std::time::SystemTime;

const ANTES: &str = "# Aula 1\n\nTexto.\n";

fn com_apontamentos(b: &Banco) -> PathBuf {
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    escrever(&a.join("apontamentos.md"), ANTES);
    a
}

fn versao(b: &Banco, aula: &Path) -> Option<String> {
    b.app.aula(&s(aula)).unwrap().apontamentos.map(|a| a.versao)
}

fn editar(aula: &Path, texto: &str, versao: Option<String>) -> PedidoGuardar {
    PedidoGuardar { aula: s(aula), texto: texto.into(), versao, repor: false, editado_em: None, copiar: false }
}

fn md(aula: &Path) -> String {
    ler_texto(&aula.join("apontamentos.md")).unwrap()
}

fn conflitos(aula: &Path) -> Vec<String> {
    nomes_na_pasta(aula).into_iter().filter(|n| n.contains("conflito")).collect()
}

fn editado_em(aula: &Path) -> Option<chrono::DateTime<chrono::Utc>> {
    ler::<AulaMeta>(&aula.join("aula.json")).unwrap().valor.editado_em
}

#[test]
fn a_aula_aberta_traz_os_apontamentos_e_a_versao_deles() {
    let b = banco();
    let a = com_apontamentos(&b);
    let lida = b.app.aula(&s(&a)).unwrap();
    let notas = lida.apontamentos.unwrap();
    assert_eq!((notas.texto.as_str(), lida.apontamentos_por_ler), (ANTES, None));
    assert_eq!(Some(notas.versao.clone()), versao(&b, &a));
    // O Bloco de Notas põe uma marca no início, que não é texto.
    escrever(&a.join("apontamentos.md"), "\u{feff}# Aula 1\r\n");
    let outra = b.app.aula(&s(&a)).unwrap().apontamentos.unwrap();
    assert_eq!(outra.texto, "# Aula 1\r\n");
    assert_ne!(outra.versao, notas.versao);
    fs::remove_file(a.join("apontamentos.md")).unwrap();
    assert_eq!(b.app.aula(&s(&a)).unwrap().apontamentos, None);
}

#[cfg(unix)]
#[test]
fn apontamentos_que_nao_se_leem_nao_sao_o_mesmo_que_nao_haver() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    let Some(sem) = SemAcesso::tirar(&a.join("apontamentos.md")) else { return };
    let lida = b.app.aula(&s(&a)).unwrap();
    assert!(lida.apontamentos.is_none() && lida.apontamentos_por_ler.is_some());
    // Sem saber o que lá está, não se grava por cima.
    assert_eq!(b.app.guardar_apontamentos(editar(&a, "novo", v)).unwrap_err().codigo, "disco");
    sem.repor();
    assert_eq!(md(&a), ANTES);
    assert!(conflitos(&a).is_empty());
}

#[test]
fn guardar_grava_o_texto_regista_a_edicao_e_da_a_versao_seguinte() {
    let b = banco();
    let a = com_apontamentos(&b);
    let g = b.app.guardar_apontamentos(editar(&a, "# Um\n", versao(&b, &a))).unwrap();
    assert_eq!((md(&a).as_str(), g.conflito.clone()), ("# Um\n", None));
    assert_eq!(Some(g.versao.clone()), versao(&b, &a));
    let primeira = editado_em(&a).expect("ficou registado");
    assert!(b.app.aula(&s(&a)).unwrap().edicoes_manuais);
    // Com a versão que se recebeu, o seguinte não é um conflito.
    let g = b.app.guardar_apontamentos(editar(&a, "# Dois\n", Some(g.versao))).unwrap();
    assert_eq!((md(&a).as_str(), g.conflito), ("# Dois\n", None));
    assert!(editado_em(&a).unwrap() >= primeira);
    assert!(conflitos(&a).is_empty());
}

#[test]
fn descartar_repoe_o_original_e_a_data_da_edicao() {
    let b = banco();
    let a = com_apontamentos(&b);
    let descartar = || {
        let antes = b.app.aula(&s(&a)).unwrap().apontamentos.unwrap();
        let g = b.app.guardar_apontamentos(editar(&a, "# Um\n", Some(antes.versao))).unwrap();
        let repor = PedidoGuardar { aula: s(&a), texto: antes.texto.clone(), versao: Some(g.versao), repor: true, editado_em: antes.editado_em.clone(), copiar: false };
        b.app.guardar_apontamentos(repor).unwrap();
        assert_eq!(md(&a), antes.texto);
        antes.editado_em
    };
    assert_eq!((descartar(), editado_em(&a)), (None, None));
    // Com uma edição anterior, é a data dela que volta.
    nucleo::biblioteca::alterar_aula(&a, |m| m.editado_em = "2026-11-03T10:00:00Z".parse().ok()).unwrap();
    assert_eq!(descartar().as_deref(), Some("2026-11-03T10:00:00Z"));
    assert_eq!(editado_em(&a).map(iso).as_deref(), Some("2026-11-03T10:00:00Z"));
}

#[test]
fn se_o_ficheiro_mudou_por_fora_ficam_as_duas_versoes() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    let outra = "# Aula 1\n\nMudado no Mac.\n";
    escrever(&a.join("apontamentos.md"), outra);
    let quando = chrono::DateTime::<chrono::Local>::from(fs::metadata(a.join("apontamentos.md")).unwrap().modified().unwrap());

    let g = b.app.guardar_apontamentos(editar(&a, "# O meu\n", v)).unwrap();
    let copia = quando.format("apontamentos.conflito-%Y-%m-%d-%H%M.md").to_string();
    assert_eq!(g.conflito.as_deref(), Some(copia.as_str()));
    assert_eq!(md(&a), "# O meu\n");
    assert_eq!(ler_texto(&a.join(&copia)).unwrap(), outra);
    // Só uma vez: a seguir, a versão é a nossa.
    assert_eq!(b.app.guardar_apontamentos(editar(&a, "# O meu 2\n", Some(g.versao.clone()))).unwrap().conflito, None);

    // Outro conflito no mesmo minuto tem outro nome, e o mesmo texto não se guarda duas vezes.
    escrever(&a.join("apontamentos.md"), "# Terceira\n");
    fs::File::options().write(true).open(a.join("apontamentos.md")).unwrap().set_modified(SystemTime::from(quando)).unwrap();
    let g2 = b.app.guardar_apontamentos(editar(&a, "# O meu 3\n", Some(g.versao.clone()))).unwrap();
    assert_eq!(g2.conflito, Some(copia.replace(".md", " (2).md")));
    escrever(&a.join("apontamentos.md"), "# Terceira\n");
    fs::File::options().write(true).open(a.join("apontamentos.md")).unwrap().set_modified(SystemTime::from(quando)).unwrap();
    let g3 = b.app.guardar_apontamentos(editar(&a, "# O meu 4\n", Some(g.versao))).unwrap();
    assert_eq!(g3.conflito, g2.conflito);
    assert_eq!(conflitos(&a).len(), 2);
}

#[test]
fn o_que_chegou_de_fora_igual_ao_que_se_escreveu_nao_e_conflito() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    escrever(&a.join("apontamentos.md"), "# Igual\n");
    let g = b.app.guardar_apontamentos(editar(&a, "# Igual\n", v)).unwrap();
    assert_eq!((g.conflito, conflitos(&a).len()), (None, 0));
}

/// A página não soube separar os blocos: antes da primeira gravação, o que lá estava fica ao lado.
#[test]
fn com_copia_o_original_fica_ao_lado_antes_de_se_gravar() {
    let b = banco();
    let a = com_apontamentos(&b);
    let copiar = |texto: &str| {
        let v = versao(&b, &a);
        b.app.guardar_apontamentos(PedidoGuardar { copiar: true, ..editar(&a, texto, v) }).unwrap()
    };
    let g = copiar("# Um\n");
    assert_eq!((g.copia.as_deref(), g.conflito), (Some("apontamentos.antes-de-editar.md"), None));
    assert_eq!(ler_texto(&a.join("apontamentos.antes-de-editar.md")).unwrap(), ANTES);
    // Outra edição não apaga a cópia da anterior; a mesma não se repete.
    assert_eq!(copiar("# Dois\n").copia.as_deref(), Some("apontamentos.antes-de-editar (2).md"));
    escrever(&a.join("apontamentos.md"), ANTES);
    assert_eq!(copiar("# Três\n").copia.as_deref(), Some("apontamentos.antes-de-editar.md"));
    assert_eq!(md(&a), "# Três\n");
    // Sem o pedir, não há cópia nenhuma.
    let v = versao(&b, &a);
    assert_eq!(b.app.guardar_apontamentos(editar(&a, "# Quatro\n", v)).unwrap().copia, None);
}

#[cfg(unix)]
#[test]
fn se_a_copia_nao_se_faz_os_apontamentos_nao_se_trocam() {
    use std::os::unix::fs::PermissionsExt;
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    fs::set_permissions(&a, fs::Permissions::from_mode(0o500)).unwrap();
    let r = b.app.guardar_apontamentos(PedidoGuardar { copiar: true, ..editar(&a, "# Um\n", v) });
    fs::set_permissions(&a, fs::Permissions::from_mode(0o700)).unwrap();
    if r.is_ok() {
        return; // quem corre como administrador escreve na mesma
    }
    assert_eq!(md(&a), ANTES);
}

/// A marca do Bloco de Notas não vai para a página e volta ao ficheiro.
#[test]
fn a_marca_do_bloco_de_notas_fica_no_ficheiro() {
    let b = banco();
    let a = com_apontamentos(&b);
    fs::write(a.join("apontamentos.md"), "\u{feff}# A\r\n").unwrap();
    let v = versao(&b, &a);
    let g = b.app.guardar_apontamentos(editar(&a, "# A\r\n\r\nb\r\n", v)).unwrap();
    assert_eq!(fs::read(a.join("apontamentos.md")).unwrap(), "\u{feff}# A\r\n\r\nb\r\n".as_bytes());
    assert_eq!((Some(g.versao), g.conflito), (versao(&b, &a), None));
}

/// Um ficheiro que não é UTF-8 não se consegue devolver igual: guarda-se uma cópia dele, mesmo sem se pedir.
#[test]
fn um_ficheiro_que_nao_e_utf8_fica_copiado_antes_de_se_gravar() {
    let b = banco();
    let a = com_apontamentos(&b);
    let latin1 = b"# Deriva\xE7\xE3o\n";
    fs::write(a.join("apontamentos.md"), latin1).unwrap();
    let v = versao(&b, &a);
    let g = b.app.guardar_apontamentos(editar(&a, "# Derivação\n", v)).unwrap();
    assert_eq!(fs::read(a.join(g.copia.unwrap())).unwrap(), latin1);
}

#[test]
fn apagados_por_fora_voltam_com_o_que_se_escreveu() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    fs::remove_file(a.join("apontamentos.md")).unwrap();
    assert_eq!(b.app.guardar_apontamentos(editar(&a, "# O meu\n", v)).unwrap().conflito, None);
    assert_eq!(md(&a), "# O meu\n");
}

#[cfg(unix)]
#[test]
fn se_nao_se_consegue_gravar_o_que_la_estava_fica_e_repetir_resulta() {
    use std::os::unix::fs::PermissionsExt;
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    fs::set_permissions(&a, fs::Permissions::from_mode(0o500)).unwrap();
    if fs::write(a.join("x"), "x").is_ok() {
        return; // quem corre como administrador escreve na mesma
    }
    let e = b.app.guardar_apontamentos(editar(&a, "# O meu\n", v.clone())).unwrap_err();
    assert!(e.codigo == "disco" && e.mensagem.starts_with("Não foi possível guardar os apontamentos"), "{e:?}");
    fs::set_permissions(&a, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(md(&a), ANTES);
    assert_eq!(b.app.guardar_apontamentos(editar(&a, "# O meu\n", v)).unwrap().conflito, None);
    assert_eq!(md(&a), "# O meu\n");
}

#[test]
fn sem_conseguir_registar_a_edicao_o_texto_fica_guardado_na_mesma() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    escrever(&a.join("aula.json"), "{ estragado");
    let g = b.app.guardar_apontamentos(editar(&a, "# O meu\n", v)).unwrap();
    assert!(g.aviso.unwrap().contains("aula.json"));
    assert_eq!(md(&a), "# O meu\n");
    assert_eq!(fs::read_to_string(a.join("aula.json")).unwrap(), "{ estragado");
    // Pedir outra vez o mesmo, com o ficheiro já bom, só regista a data.
    escrever_aula(&a, "Aula 1", dia(2026, 10, 1));
    let antes = fs::metadata(a.join("apontamentos.md")).unwrap().modified().unwrap();
    let g = b.app.guardar_apontamentos(editar(&a, "# O meu\n", Some(g.versao))).unwrap();
    assert_eq!((g.aviso, g.conflito), (None, None));
    assert!(editado_em(&a).is_some());
    assert_eq!(fs::metadata(a.join("apontamentos.md")).unwrap().modified().unwrap(), antes);
}

#[test]
fn so_se_grava_em_aulas_da_pasta() {
    let b = banco();
    let a = com_apontamentos(&b);
    let fora = b.pasta.caminho("Fora/x/y");
    escrever_aula(&fora, "Fora", dia(2026, 10, 1));
    for mau in [fora.clone(), a.join(".."), a.parent().unwrap().to_path_buf(), a.join("slides")] {
        assert_eq!(b.app.guardar_apontamentos(editar(&mau, "x", None)).unwrap_err().codigo, "caminho", "{mau:?}");
    }
    assert!(!fora.join("apontamentos.md").exists());
}

/// A fila copia os atuais e põe os novos no lugar: uma gravação pelo meio perdia-se.
#[test]
fn guardar_espera_que_a_fila_acabe_de_trocar_os_apontamentos() {
    let b = banco();
    let a = com_apontamentos(&b);
    let v = versao(&b, &a);
    let trinco = trinco_dos_apontamentos();
    let (app, pedido) = (b.app.clone(), editar(&a, "# O meu\n", v));
    let outra = std::thread::spawn(move || app.guardar_apontamentos(pedido).unwrap());
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(md(&a), ANTES);
    escrever(&a.join("apontamentos.md"), "# Gerados agora\n");
    drop(trinco);
    let g = outra.join().unwrap();
    assert_eq!(md(&a), "# O meu\n");
    assert_eq!(ler_texto(&a.join(g.conflito.unwrap())).unwrap(), "# Gerados agora\n");
}

#[test]
fn o_que_o_recap_grava_nao_se_toma_por_uma_mudanca_de_fora() {
    let b = banco();
    let a = com_apontamentos(&b);
    b.app.cursos().unwrap();
    let mudou = || b.avisos.lock().unwrap().iter().filter(|a| **a == Aviso::PastaMudou).count();
    std::thread::sleep(Duration::from_millis(1500));
    let antes = mudou();
    let v = versao(&b, &a);
    b.app.guardar_apontamentos(editar(&a, "# O meu\n", v)).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(mudou(), antes);
}

#[test]
fn a_editar_fechar_passa_primeiro_pela_pagina() {
    let b = banco();
    b.app.arranque();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    b.app.a_editar(true);
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aEditar"));
    b.app.fecho_visto();
    b.app.a_editar(false);
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    // A página voltou a abrir: já não há edição nenhuma.
    b.app.a_editar(true);
    b.app.arranque();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
}

#[test]
fn so_se_abrem_links_da_web() {
    let b = banco();
    b.app.abrir_ligacao("https://exemplo.pt/a?b=ç#d").unwrap();
    b.app.abrir_ligacao("HTTP://exemplo.pt").unwrap();
    assert_eq!(*b.sistema.ligacoes.lock().unwrap(), ["https://exemplo.pt/a?b=%C3%A7#d", "http://exemplo.pt/"]);
    let longo = format!("https://a.pt/{}", "a".repeat(3000));
    for mau in ["file:///C:/Windows/System32/calc.exe", "C:\\Windows\\System32\\calc.exe", "javascript:alert(1)", "ms-settings:", "https://", "\\\\mau\\x", "http://a:b@mau.pt", "", &longo] {
        assert_eq!(b.app.abrir_ligacao(mau).unwrap_err().codigo, "ligacao", "{mau}");
    }
    assert_eq!(b.sistema.ligacoes.lock().unwrap().len(), 2);
}
