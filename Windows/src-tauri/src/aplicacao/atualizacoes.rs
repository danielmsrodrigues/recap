//! O que as atualizações têm a ver com o resto da app: quando se procuram, e o que se perdia ou parava se o Recap se fechasse agora.

use super::*;

/// O mesmo que `motivo_de`, e também as aulas que só esperam a vez: quem instala deve saber que elas param um bocado.
pub fn motivo_para_nao_instalar(jobs: impl Iterator<Item = (EstadoJob, bool)> + Clone) -> Option<&'static str> {
    let a_espera = |(estado, _)| matches!(estado, EstadoJob::EmEspera | EstadoJob::Pausado);
    motivo_de(jobs.clone()).or_else(|| jobs.clone().any(a_espera).then_some("emEspera"))
}

fn hoje() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

impl Aplicacao {
    /// Ao abrir, procura-se uma vez por dia. Sem as definições lidas não se sabe, e não se procura.
    pub fn falta_procurar_hoje(&self) -> bool {
        self.definicoes.carregar().is_ok() && self.definicoes.atuais().procurou_atualizacoes != hoje()
    }

    /// Só quando houve resposta: um dia que comece sem rede não fica sem procura.
    pub fn procurou_atualizacoes(&self) {
        // Sem se conseguir gravar, procura-se outra vez quando se voltar a abrir.
        let _ = self.definicoes.alterar(|d| d.procurou_atualizacoes = hoje());
    }

    /// Tudo o que parava ou se perdia se o Recap se fechasse agora, pelos nomes que a página conhece. "aEditar" só vem sozinho: com
    /// outro motivo, a página já grava o que se está a editar antes de perguntar.
    pub fn motivos_para_nao_instalar(&self) -> Vec<&'static str> {
        let jobs = self.com_fila(|f| f.estado()).unwrap_or_default();
        let mut motivos: Vec<_> = motivo_para_nao_instalar(jobs.iter().map(|j| (j.estado, j.perde_se_ao_fechar))).into_iter().collect();
        motivos.extend(self.estudo.motivo_para_nao_fechar());
        if self.exportacoes.a_fazer_um_pdf() {
            motivos.push("aExportar");
        }
        if motivos.is_empty() && self.a_editar.load(SeqCst) {
            motivos.push("aEditar");
        }
        motivos
    }

    /// Porque é que ainda não se instala, depois de a pessoa dizer que sim aos `aceites`: só o que ela leu conta. Se apareceu outro
    /// motivo, vêm todos.
    pub fn falta_aceitar_para_instalar(&self, aceites: &[String]) -> Vec<&'static str> {
        let motivos = self.motivos_para_nao_instalar();
        if motivos.iter().all(|m| aceite(m, aceites)) {
            return Vec::new();
        }
        motivos
    }

    /// Fica escrito de que versão se saiu: se for a mesma que se volta a abrir, o instalador não fez o trabalho dele.
    pub fn vai_instalar(&self) {
        let _ = self.definicoes.alterar(|d| d.a_atualizar_de = nucleo::VERSAO.to_string());
    }

    pub fn nao_instalou(&self) {
        let _ = self.definicoes.alterar(|d| d.a_atualizar_de.clear());
    }

    /// O `terminar` já correu: a app só serve para se fechar.
    pub fn terminou(&self) -> bool {
        self.com_fila(|_| ()).is_err()
    }

    pub(super) fn aviso_da_atualizacao(&self) -> Option<String> {
        let de = self.definicoes.atuais().a_atualizar_de;
        if de.is_empty() {
            return None;
        }
        self.nao_instalou();
        (de == nucleo::VERSAO).then(|| format!("A atualização do Recap não ficou instalada: continuas na versão {de}. As aulas estão como estavam. Podes tentar outra vez nas Definições."))
    }
}
